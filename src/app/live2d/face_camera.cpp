// `FaceCamera` 구현: libcamera 캡처(요청 재사용, 버퍼 mmap), 최신 프레임 전달, 검출 스레드(축소·회전·libfacedetection, 방향 탐색),
// 압축 스레드(NV12 -> libjpeg 원시 YUV 입력). libjpeg 오류는 `longjmp`로 받아 그 장만 버린다(기본 처리는 프로세스를 끝낸다).
// CameraManager는 프로세스에 하나만 두고 처음 쓸 때 시작한다(카메라는 켜 있는 동안에만 잡는다).
// 카메라가 켜져 있는 동안 카메라 옆 LED(`/sys/class/leds/green:camera`, 커널 드라이버 `src/os/kernel/drivers/leds-aw2016.c`)를
// 설정 밝기(`setLedLevel`, 0~100%)로 켠다. 설정 값은 제곱 곡선으로 LED의 `max_brightness`에 맞춘다(50%가 전원 표시등과 같은 밝기).
#include "face_camera.hpp"

#include <libcamera/libcamera.h>

#include "facedetectcnn.h"

#include <jpeglib.h>

#include <csetjmp>
#include <cstdio>

#include <fcntl.h>
#include <sys/mman.h>
#include <sys/resource.h>
#include <sched.h>
#include <unistd.h>

#include <algorithm>
#include <chrono>
#include <cmath>
#include <condition_variable>
#include <cstring>
#include <mutex>
#include <thread>
#include <vector>

using namespace libcamera;

namespace {

constexpr const char *kCameraLed = "/sys/class/leds/green:camera/brightness";
constexpr const char *kCameraLedMax = "/sys/class/leds/green:camera/max_brightness";
constexpr int kWidth = 320;
constexpr int kHeight = 240;
constexpr int kDetectWidth = kHeight / 2;
constexpr int kDetectHeight = kWidth / 2;
constexpr auto kDetectEvery = std::chrono::milliseconds(100);
constexpr int kMinConfidence = 20;
constexpr int kSureConfidence = 50;
constexpr float kNear = 0.35f;
constexpr int kLoseAfter = 30;
constexpr int kStreamWidth = 1296;
constexpr int kStreamHeight = 972;
constexpr int kJpegQuality = 80;
constexpr int kMaxWanted = 2;

/// 카메라 옆 LED의 최대 밝기(`max_brightness`). 읽지 못하면 0이다.
int cameraLedMax()
{
    FILE *f = std::fopen(kCameraLedMax, "re");
    int max = 0;
    if (f) {
        if (std::fscanf(f, "%d", &max) != 1)
            max = 0;
        std::fclose(f);
    }
    return max;
}

/// 설정 밝기(0~100%)를 LED 값으로 바꾼다. 눈에 고르게 보이도록 제곱 곡선을 쓰며, 0이 아니면 최소 1이다.
int ledValue(int percent, int max)
{
    if (percent <= 0 || max <= 0)
        return 0;
    const double p = std::min(percent, 100) / 100.0;
    return std::max(1, int(std::lround(max * p * p)));
}

/// 카메라 옆 LED에 값을 쓴다. LED가 없거나 권한이 없으면 아무것도 하지 않는다.
void writeCameraLed(int value)
{
    const int fd = ::open(kCameraLed, O_WRONLY | O_CLOEXEC);
    if (fd < 0)
        return;
    char text[16];
    const int len = std::snprintf(text, sizeof text, "%d\n", value);
    [[maybe_unused]] const ssize_t n = ::write(fd, text, size_t(len));
    ::close(fd);
}

struct JpegError {
    jpeg_error_mgr mgr;
    std::jmp_buf jump;
};

void jpegFail(j_common_ptr info)
{
    std::longjmp(reinterpret_cast<JpegError *>(info->err)->jump, 1);
}

bool encodeNv12(const unsigned char *y, const unsigned char *uv, int w, int h, std::vector<unsigned char> &u, std::vector<unsigned char> &v, std::vector<unsigned char> &out)
{
    const int cw = w / 2, ch = h / 2;
    u.resize(size_t(cw) * ch);
    v.resize(size_t(cw) * ch);
    for (int i = 0; i < cw * ch; i++) {
        u[i] = uv[2 * i];
        v[i] = uv[2 * i + 1];
    }
    jpeg_compress_struct c {};
    JpegError err {};
    c.err = jpeg_std_error(&err.mgr);
    err.mgr.error_exit = jpegFail;
    unsigned char *mem = nullptr;
    unsigned long size = 0;
    if (setjmp(err.jump)) {
        jpeg_destroy_compress(&c);
        std::free(mem);
        return false;
    }
    jpeg_create_compress(&c);
    jpeg_mem_dest(&c, &mem, &size);
    c.image_width = w;
    c.image_height = h;
    c.input_components = 3;
    c.in_color_space = JCS_YCbCr;
    jpeg_set_defaults(&c);
    jpeg_set_colorspace(&c, JCS_YCbCr);
    jpeg_set_quality(&c, kJpegQuality, TRUE);
    c.raw_data_in = TRUE;
    c.dct_method = JDCT_IFAST;
    c.comp_info[0].h_samp_factor = 2;
    c.comp_info[0].v_samp_factor = 2;
    c.comp_info[1].h_samp_factor = c.comp_info[1].v_samp_factor = 1;
    c.comp_info[2].h_samp_factor = c.comp_info[2].v_samp_factor = 1;
    jpeg_start_compress(&c, TRUE);
    JSAMPROW yr[16], ur[8], vr[8];
    JSAMPARRAY planes[3] = { yr, ur, vr };
    for (int row = 0; row < h; row += 16) {
        for (int i = 0; i < 16; i++)
            yr[i] = const_cast<unsigned char *>(y) + size_t(std::min(row + i, h - 1)) * w;
        for (int i = 0; i < 8; i++) {
            const int r = std::min(row / 2 + i, ch - 1);
            ur[i] = u.data() + size_t(r) * cw;
            vr[i] = v.data() + size_t(r) * cw;
        }
        jpeg_write_raw_data(&c, planes, 16);
    }
    jpeg_finish_compress(&c);
    out.assign(mem, mem + size);
    jpeg_destroy_compress(&c);
    std::free(mem);
    return true;
}

CameraManager *manager()
{
    static std::unique_ptr<CameraManager> instance;
    static bool started = false;
    if (!instance)
        instance = std::make_unique<CameraManager>();
    if (!started)
        started = instance->start() == 0;
    return started ? instance.get() : nullptr;
}

void lowerPriority()
{
    cpu_set_t set;
    CPU_ZERO(&set);
    CPU_SET(4, &set);
    CPU_SET(5, &set);
    sched_setaffinity(0, sizeof set, &set);
    setpriority(PRIO_PROCESS, gettid(), 5);
}

}

struct FaceCamera::Impl {
    std::shared_ptr<Camera> camera;
    std::unique_ptr<CameraConfiguration> config;
    std::unique_ptr<FrameBufferAllocator> allocator;
    std::vector<std::unique_ptr<Request>> requests;
    struct Mapping {
        void *addr;
        size_t length;
    };
    std::vector<std::pair<FrameBuffer *, Mapping>> maps;
    Stream *stream = nullptr;
    unsigned stride = 0;
    unsigned width = 0;
    unsigned height = 0;

    std::mutex lock;
    std::condition_variable wake;
    std::vector<unsigned char> latest;
    bool fresh = false;
    bool stopping = false;
    std::thread worker;
    std::function<void(const Result &)> onResult;
    std::function<void(std::vector<unsigned char> &&, int, int)> onJpeg;
    Mode mode = Mode::Detect;
    int wanted = 0;

    const Mapping *mapping(FrameBuffer *buffer) const
    {
        for (const auto &m : maps)
            if (m.first == buffer)
                return &m.second;
        return nullptr;
    }

    void completed(Request *request)
    {
        if (request->status() == Request::RequestCancelled)
            return;
        FrameBuffer *buffer = request->buffers().begin()->second;
        const Mapping *m = mapping(buffer);
        if (m) {
            const auto &planes = buffer->planes();
            const auto *base = static_cast<const unsigned char *>(m->addr);
            const auto *src = base + planes[0].offset;
            const auto *uvSrc = planes.size() > 1 ? base + planes[1].offset : src + size_t(stride) * height;
            std::lock_guard<std::mutex> guard(lock);
            const bool stream = mode == Mode::Stream;
            if (!stream || (wanted > 0 && !fresh)) {
                const size_t ySize = size_t(width) * height;
                latest.resize(stream ? ySize + ySize / 2 : ySize);
                for (unsigned y = 0; y < height; y++)
                    std::memcpy(latest.data() + size_t(y) * width, src + size_t(y) * stride, width);
                if (stream)
                    for (unsigned y = 0; y < height / 2; y++)
                        std::memcpy(latest.data() + ySize + size_t(y) * width, uvSrc + size_t(y) * stride, width);
                fresh = true;
                wake.notify_one();
            }
        }
        if (stopping)
            return;
        request->reuse(Request::ReuseBuffers);
        camera->queueRequest(request);
    }

    void detectLoop()
    {
        lowerPriority();
        std::vector<unsigned char> frame, bgr(size_t(kDetectWidth) * kDetectHeight * 3);
        std::vector<unsigned char> result(FACEDETECTION_RESULT_BUFFER_SIZE);
        bool clockwise = true;
        bool locked = false;
        bool havePrev = false;
        float px = 0, py = 0;
        int misses = 0;
        int detections = 0;
        float rate = 0;
        auto window = std::chrono::steady_clock::now();
        auto last = window - kDetectEvery;
        while (true) {
            {
                std::unique_lock<std::mutex> guard(lock);
                wake.wait(guard, [this] { return fresh || stopping; });
                if (stopping)
                    return;
                const auto now = std::chrono::steady_clock::now();
                if (now - last < kDetectEvery) {
                    fresh = false;
                    continue;
                }
                last = now;
                frame.swap(latest);
                fresh = false;
            }
            if (frame.size() < size_t(width) * height)
                continue;

            const unsigned w = width / 2, h = height / 2;
            for (unsigned sy = 0; sy < h && sy < unsigned(kDetectWidth); sy++) {
                const unsigned char *r0 = frame.data() + size_t(sy * 2) * width;
                const unsigned char *r1 = r0 + width;
                for (unsigned sx = 0; sx < w && sx < unsigned(kDetectHeight); sx++) {
                    const unsigned char v = (r0[sx * 2] + r0[sx * 2 + 1] + r1[sx * 2] + r1[sx * 2 + 1] + 2) / 4;
                    const unsigned dx = clockwise ? (kDetectWidth - 1 - sy) : sy;
                    const unsigned dy = clockwise ? sx : (kDetectHeight - 1 - sx);
                    unsigned char *p = bgr.data() + (size_t(dy) * kDetectWidth + dx) * 3;
                    p[0] = p[1] = p[2] = v;
                }
            }

            {
                int hist[256] = {};
                for (size_t i = 0; i < bgr.size(); i += 3)
                    hist[bgr[i]]++;
                int cdf[256], sum = 0;
                for (int i = 0; i < 256; i++)
                    cdf[i] = sum += hist[i];
                int low = 0;
                while (low < 255 && cdf[low] == 0)
                    low++;
                const int total = int(bgr.size() / 3), span = std::max(1, total - cdf[low]);
                unsigned char map[256];
                for (int i = 0; i < 256; i++)
                    map[i] = (unsigned char)std::clamp((cdf[i] - cdf[low]) * 255 / span, 0, 255);
                for (size_t i = 0; i < bgr.size(); i += 3)
                    bgr[i] = bgr[i + 1] = bgr[i + 2] = map[bgr[i]];
            }

            int *faces = facedetect_cnn(result.data(), bgr.data(), kDetectWidth, kDetectHeight, kDetectWidth * 3);
            int best = -1, bestArea = 0;
            float bx = 0, by = 0;
            for (int i = 0; faces && i < *faces; i++) {
                const short *f = reinterpret_cast<const short *>(faces + 1) + FACEDETECTION_RESULT_STRIDE_SHORTS * i;
                const int area = f[3] * f[4];
                const float fx = (f[1] + f[3] / 2.0f) / kDetectWidth * 2 - 1;
                const float fy = 1 - (f[2] + f[4] / 2.0f) / kDetectHeight * 2;
                const bool near = havePrev && std::hypot(fx - px, fy - py) < kNear;
                const bool accept = f[0] >= kSureConfidence || (f[0] >= kMinConfidence && near);
                if (accept && area > bestArea) {
                    best = i;
                    bestArea = area;
                    bx = fx;
                    by = fy;
                }
            }
            bool candidate = false;
            float cx = 0, cy = 0;
            for (int i = 0; best < 0 && faces && i < *faces; i++) {
                const short *f = reinterpret_cast<const short *>(faces + 1) + FACEDETECTION_RESULT_STRIDE_SHORTS * i;
                if (f[0] >= kMinConfidence) {
                    candidate = true;
                    cx = (f[1] + f[3] / 2.0f) / kDetectWidth * 2 - 1;
                    cy = 1 - (f[2] + f[4] / 2.0f) / kDetectHeight * 2;
                }
            }

            detections++;
            const auto now = std::chrono::steady_clock::now();
            const float secs = std::chrono::duration<float>(now - window).count();
            if (secs >= 1.0f) {
                rate = detections / secs;
                detections = 0;
                window = now;
            }

            Result out;
            out.rate = rate;
            if (best >= 0) {
                const short *f = reinterpret_cast<const short *>(faces + 1) + FACEDETECTION_RESULT_STRIDE_SHORTS * best;
                out.found = true;
                out.x = bx;
                out.y = by;
                out.size = float(f[3]) / kDetectWidth;
                locked = true;
                misses = 0;
                havePrev = true;
                px = bx;
                py = by;
            } else if (candidate) {
                havePrev = true;
                px = cx;
                py = cy;
                misses = 0;
            } else if (locked) {
                if (misses == kLoseAfter)
                    havePrev = false;
                if (++misses > kLoseAfter)
                    locked = false;
            } else {
                clockwise = !clockwise;
                havePrev = false;
            }
            if (onResult)
                onResult(out);
        }
    }

    void streamLoop()
    {
        lowerPriority();
        std::vector<unsigned char> frame, u, v;
        while (true) {
            {
                std::unique_lock<std::mutex> guard(lock);
                wake.wait(guard, [this] { return fresh || stopping; });
                if (stopping)
                    return;
                frame.swap(latest);
                fresh = false;
                if (wanted > 0)
                    wanted--;
            }
            const size_t ySize = size_t(width) * height;
            if (frame.size() < ySize + ySize / 2)
                continue;
            std::vector<unsigned char> jpeg;
            if (encodeNv12(frame.data(), frame.data() + ySize, int(width), int(height), u, v, jpeg) && onJpeg)
                onJpeg(std::move(jpeg), int(width), int(height));
        }
    }

    bool open(int index, int w, int h, std::string *error);

    int ledLevel = 50;
    int ledMax = -1;
    bool running = false;

    void release()
    {
        if (camera) {
            camera->requestCompleted.disconnect(this);
            camera->release();
        }
        requests.clear();
        for (auto &m : maps)
            munmap(m.second.addr, m.second.length);
        maps.clear();
        allocator.reset();
        config.reset();
        camera.reset();
        stream = nullptr;
    }
};

FaceCamera::FaceCamera()
    : d(std::make_unique<Impl>())
{
}

FaceCamera::~FaceCamera() { stop(); }

bool FaceCamera::Impl::open(int index, int w, int h, std::string *error)
{
    CameraManager *cm = manager();
    if (!cm) {
        *error = "cannot start libcamera";
        return false;
    }
    auto cameras = cm->cameras();
    std::sort(cameras.begin(), cameras.end(), [](const auto &a, const auto &b) { return a->id() < b->id(); });
    if (index < 0 || index >= int(cameras.size())) {
        *error = "no camera " + std::to_string(index) + " (found " + std::to_string(cameras.size()) + ")";
        return false;
    }
    camera = cameras[index];
    if (camera->acquire() != 0) {
        camera.reset();
        *error = kBusy;
        return false;
    }
    config = camera->generateConfiguration({ StreamRole::Viewfinder });
    if (!config) {
        release();
        *error = "cannot configure the camera";
        return false;
    }
    StreamConfiguration &cfg = config->at(0);
    cfg.pixelFormat = formats::NV12;
    cfg.size = { unsigned(w), unsigned(h) };
    cfg.bufferCount = 4;
    if (config->validate() == CameraConfiguration::Invalid || cfg.pixelFormat != formats::NV12 || camera->configure(config.get()) != 0) {
        release();
        *error = "the camera cannot give NV12 frames";
        return false;
    }
    stream = cfg.stream();
    stride = cfg.stride;
    width = cfg.size.width;
    height = cfg.size.height;

    allocator = std::make_unique<FrameBufferAllocator>(camera);
    if (allocator->allocate(stream) < 0) {
        release();
        *error = "cannot allocate camera buffers";
        return false;
    }
    for (const auto &buffer : allocator->buffers(stream)) {
        size_t length = 0;
        for (const auto &plane : buffer->planes())
            length = std::max<size_t>(length, plane.offset + plane.length);
        void *addr = mmap(nullptr, length, PROT_READ, MAP_SHARED, buffer->planes()[0].fd.get(), 0);
        if (addr == MAP_FAILED) {
            release();
            *error = "cannot map camera buffers";
            return false;
        }
        maps.push_back({ buffer.get(), { addr, length } });
        std::unique_ptr<Request> request = camera->createRequest();
        if (!request || request->addBuffer(stream, buffer.get()) != 0) {
            release();
            *error = "cannot create camera requests";
            return false;
        }
        requests.push_back(std::move(request));
    }
    return true;
}

bool FaceCamera::begin(std::string *error)
{
    d->stopping = false;
    d->fresh = false;
    d->wanted = 0;
    d->camera->requestCompleted.connect(d.get(), &Impl::completed);
    ControlList controls(controls::controls);
    const int64_t limits[2] = { 33333, 100000 };
    controls.set(controls::FrameDurationLimits, Span<const int64_t, 2>(limits));
    const bool ev = d->camera->controls().count(&controls::ExposureValue) > 0;
    if (ev)
        controls.set(controls::ExposureValue, 1.5f);
    if (d->camera->start(&controls) != 0) {
        d->release();
        *error = "cannot start the camera";
        return false;
    }
    d->running = true;
    applyLed(true);
    if (d->mode == Mode::Stream)
        d->worker = std::thread([this] { d->streamLoop(); });
    else
        d->worker = std::thread([this] { d->detectLoop(); });
    for (auto &request : d->requests) {
        request->controls().set(controls::FrameDurationLimits, Span<const int64_t, 2>(limits));
        if (ev)
            request->controls().set(controls::ExposureValue, 1.5f);
        d->camera->queueRequest(request.get());
    }
    return true;
}

bool FaceCamera::start(int index, std::function<void(const Result &)> onResult, std::string *error)
{
    stop();
    if (!d->open(index, kWidth, kHeight, error))
        return false;
    d->mode = Mode::Detect;
    d->onResult = std::move(onResult);
    return begin(error);
}

bool FaceCamera::startStream(int index, std::function<void(std::vector<unsigned char> &&, int, int)> onJpeg, std::string *error)
{
    stop();
    if (!d->open(index, kStreamWidth, kStreamHeight, error))
        return false;
    d->mode = Mode::Stream;
    d->onJpeg = std::move(onJpeg);
    return begin(error);
}

void FaceCamera::setLedLevel(int percent)
{
    percent = std::clamp(percent, 0, 100);
    if (percent == d->ledLevel)
        return;
    d->ledLevel = percent;
    if (d->running)
        applyLed(true);
}

void FaceCamera::applyLed(bool on)
{
    if (on && d->ledMax < 0)
        d->ledMax = cameraLedMax();
    writeCameraLed(on ? ledValue(d->ledLevel, d->ledMax) : 0);
}

void FaceCamera::requestFrame()
{
    std::lock_guard<std::mutex> guard(d->lock);
    if (d->wanted < kMaxWanted)
        d->wanted++;
}

void FaceCamera::stop()
{
    if (!d->camera)
        return;
    {
        std::lock_guard<std::mutex> guard(d->lock);
        d->stopping = true;
        d->wake.notify_all();
    }
    d->camera->stop();
    d->running = false;
    applyLed(false);
    if (d->worker.joinable())
        d->worker.join();
    d->release();
    d->onResult = nullptr;
    d->onJpeg = nullptr;
}
