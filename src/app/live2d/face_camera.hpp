// 얼굴 추적의 카메라·검출 부분(Qt를 쓰지 않는다). libcamera로 앞면 카메라 영상을 받아, 덱 안에서 libfacedetection으로 얼굴을 찾거나(로컬 모드)
// JPEG로 압축해 넘긴다(스트림 모드, 어시스턴트 서버로 보내는 데 쓴다).
// libcamera 헤더가 `emit`, `signals` 같은 이름을 써서 Qt 매크로와 충돌하므로, Qt 쪽(`FaceTracker`)과 파일을 나눴다.
//
// 흐름
//   카메라  ISP가 320×240 NV12로 줄여 보낸다. 노출 보정 +1.5(역광에서 얼굴 쪽을 밝게)와 프레임 길이 33~100ms를 요청한다.
//          (덱에서 시험했을 때 프레임 길이는 33.6ms에서 늘지 않았다. libcamera 0.7 rkisp1 자동 노출이 이 센서에서 프레임 길이를 바꾸지 않는 것으로 보인다.)
//          완료된 요청에서 밝기(Y) 평면만 복사해 두고 요청을 바로 다시 넣는다(libcamera 스레드).
//   검출    별도 스레드가 최신 프레임을 초당 최대 10번 가져와 절반으로 줄이고 세로(120×160)로 돌려 검출한다.
//          검출 전에 밝기 히스토그램을 평활화한다(역광에서 어두운 얼굴을 살린다).
//          덱 화면은 세로, 센서는 가로로 달려 있어 영상이 90도 돌아가 있다. 어느 쪽으로 돌려야 하는지는 정하지 않고,
//          얼굴을 못 찾는 동안 두 방향을 번갈아 시도하다가 찾으면 그 방향에 머문다(3초 동안 못 찾으면 다시 번갈아 시도한다).
//          검출 스레드는 큰 코어(CPU 4, 5)에 두고 우선순위를 낮춘다(120×160 한 번에 A72에서 약 28ms).
//   판정    신뢰도 50 이상이면 바로 얼굴로 본다. 20~49는 직전 위치(직전 검출이나 후보) 근처일 때만 인정해, 낮은 신뢰도의 오검출이 시선을 끌지 않게 한다.
//   스트림  ISP가 1296×972 NV12(센서의 2×2 비닝 모드라 어두운 곳에서 노이즈가 적다)로 보낸다. `requestFrame()`으로 요청한 만큼만(최대 2장)
//          다음 프레임을 복사해, 별도 스레드가 libjpeg의 원시 YUV 입력(4:2:0, RGB 변환 없음, 품질 80)으로 압축해 `onJpeg`로 넘긴다.
//          회전은 하지 않는다(받는 쪽이 세로로 돌린다).
//   결과    인정한 얼굴 중 가장 큰 것의 중심을 세로 영상 기준 -1~1(가운데 0, 위쪽 +y)과 얼굴 너비 비율로 알린다(검출 스레드에서 호출).
#pragma once

#include <functional>
#include <memory>
#include <string>
#include <vector>

class FaceCamera
{
public:
    struct Result {
        bool found = false;
        float x = 0;
        float y = 0;
        float size = 0;
        float rate = 0;
    };

    /// 카메라를 다른 곳에서 쓰고 있어 시작하지 못했을 때 `start`가 돌려주는 오류 문자열
    static constexpr const char *kBusy = "camera is busy";

    enum class Mode { Detect, Stream };

    FaceCamera();
    ~FaceCamera();

    /// `index`번째 카메라(카메라 ID 이름순)를 켜고 검출을 시작한다. 실패하면 이유를 `error`에 넣고 false를 돌려준다.
    bool start(int index, std::function<void(const Result &)> onResult, std::string *error);
    /// 스트림 모드로 `index`번째 카메라를 켠다. 압축한 JPEG와 영상 크기를 `onJpeg`로 넘긴다(압축 스레드에서 호출).
    bool startStream(int index, std::function<void(std::vector<unsigned char> &&jpeg, int width, int height)> onJpeg, std::string *error);
    /// 스트림 모드에서 한 장을 더 요청한다(쌓인 요청은 최대 2장).
    void requestFrame();
    /// 카메라와 검출 스레드를 멈춘다. 이미 멈췄으면 아무 일도 하지 않는다.
    void stop();
    /// 카메라가 켜져 있는 동안 켜는 카메라 옆 LED의 밝기(0~100%, 0이면 켜지 않음). 켜져 있으면 바로 반영한다.
    void setLedLevel(int percent);

private:
    bool begin(std::string *error);
    void applyLed(bool on);

    struct Impl;
    std::unique_ptr<Impl> d;
};
