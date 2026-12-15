// `FaceTracker` 구현: 카메라(`FaceCamera`)를 켜고 끄며, 어시스턴트 서버가 설정되어 있으면 WebSocket으로 영상을 보내 결과를 받는다.
// 서버에 붙기 전과 끊긴 동안에는 덱 안에서 검출한다(로컬 모드). 서버가 인증을 마치면(`ready`) 카메라를 스트림 모드로 바꾸고,
// 결과를 받을 때마다 다음 장을 요청한다(한 번에 한 장. 서버가 느릴 때 두 장을 겹쳐 보내면 줄을 서는 만큼 지연만 늘었다). 끊기면 로컬 모드로 돌아가 3초 뒤 다시 접속한다.
// 검출·압축 스레드가 보낸 결과와 JPEG는 `this`를 문맥으로 한 큐 호출로 GUI 스레드에 옮기므로, 이 객체가 지워지면 남은 호출은 버려진다.
// 얼굴을 찾거나 놓칠 때, 서버에 붙거나 끊길 때, 원격 모드에서 10초마다(초당 결과 수, 왕복 시간, 서버 처리 시간) 표준 오류에 한 줄 남긴다(`[face]`).
// 얼굴 위치는 One Euro 필터로 거른다(천천히 움직일 때는 강하게 걸러 검출 상자의 떨림을 없애고, 빠르게 움직일 때는 약하게 걸러 늦게 따라가지 않게 한다).
// 얼굴을 새로 찾으면 필터를 그 위치에서 다시 시작한다.
// 결과는 초당 몇 번만 오므로(원격 4~6번) 그대로 쓰면 시선이 결과마다 멈췄다 움직인다. 그래서 거른 위치를 목표로 두고,
// 60Hz 타이머가 필터가 추정한 속도로 목표를 최대 0.2초 앞당긴 뒤 감쇠 스프링(SmoothDamp, 0.15초)으로 `point`를 그쪽으로 옮긴다.
// 카메라가 사용 중이면(화면이 다시 만들어질 때 이전 인스턴스가 아직 카메라를 놓지 않은 경우) 0.5초 간격으로 10번까지 다시 시도한다.
#include "FaceTracker.hpp"
#include "face_camera.hpp"

#include <QFile>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QMetaObject>
#include <QTimer>
#include <QtEndian>

#include <cmath>
#include <cstdio>
#include <cstring>
#include <string>

namespace {
constexpr qint64 kHoldMs = 1500;
constexpr int kRetryMs = 500;
constexpr int kRetries = 10;
constexpr int kReconnectMs = 3000;
constexpr qint64 kStatsMs = 10000;
constexpr double kMinCutoffHz = 0.6;
constexpr double kBeta = 0.4;
constexpr double kDerivativeCutoffHz = 1.0;
constexpr int kGlideMs = 16;
constexpr double kGlideSmoothS = 0.15;
constexpr double kPredictMaxS = 0.2;

double smoothDamp(double current, double target, double &velocity, double smoothTime, double dt)
{
    const double omega = 2.0 / smoothTime;
    const double x = omega * dt;
    const double decay = 1.0 / (1.0 + x + 0.48 * x * x + 0.235 * x * x * x);
    const double change = current - target;
    const double temp = (velocity + omega * change) * dt;
    velocity = (velocity - omega * temp) * decay;
    return target + (change + temp) * decay;
}

double smoothing(double cutoffHz, double dt)
{
    const double tau = 1.0 / (2 * M_PI * cutoffHz);
    return 1.0 / (1.0 + tau / dt);
}
}

double FaceTracker::OneEuro::filter(double value, double dt)
{
    if (!ready || dt <= 0) {
        ready = true;
        x = value;
        dx = 0;
        return x;
    }
    const double rawDx = (value - x) / dt;
    dx += smoothing(kDerivativeCutoffHz, dt) * (rawDx - dx);
    x += smoothing(kMinCutoffHz + kBeta * std::abs(dx), dt) * (value - x);
    return x;
}

FaceTracker::FaceTracker(QObject *parent)
    : QObject(parent)
    , m_cam(std::make_unique<FaceCamera>())
{
    const QByteArray path = qgetenv("TOSS_ASSISTANT_CONFIG");
    QFile file(path.isEmpty() ? QStringLiteral("/etc/tossfront/assistant.json") : QString::fromLocal8Bit(path));
    if (file.open(QIODevice::ReadOnly)) {
        const QJsonObject config = QJsonDocument::fromJson(file.readAll()).object();
        m_server = config.value(QStringLiteral("server")).toString();
        m_token = config.value(QStringLiteral("token")).toString();
        m_rotation = config.value(QStringLiteral("rotation")).toString();
    }
    m_reconnect.setSingleShot(true);
    m_reconnect.setInterval(kReconnectMs);
    connect(&m_reconnect, &QTimer::timeout, this, &FaceTracker::connectServer);
    connect(&m_socket, &QWebSocket::connected, this, [this] {
        m_socket.sendTextMessage(QString::fromUtf8(QJsonDocument(QJsonObject {
            { QStringLiteral("type"), QStringLiteral("hello") },
            { QStringLiteral("token"), m_token },
            { QStringLiteral("rotation"), m_rotation.isEmpty() ? QStringLiteral("auto") : m_rotation },
        }).toJson(QJsonDocument::Compact)));
    });
    connect(&m_socket, &QWebSocket::textMessageReceived, this, &FaceTracker::serverMessage);
    connect(&m_socket, &QWebSocket::disconnected, this, &FaceTracker::serverLost);
    m_glide.setInterval(kGlideMs);
    m_glide.setTimerType(Qt::PreciseTimer);
    connect(&m_glide, &QTimer::timeout, this, &FaceTracker::glide);
}

FaceTracker::~FaceTracker()
{
    m_reconnect.stop();
    m_glide.stop();
    m_socket.abort();
    m_cam->stop();
}

void FaceTracker::setActive(bool active)
{
    if (active == m_active)
        return;
    m_active = active;
    emit activeChanged();
    restart();
}

void FaceTracker::setCamera(int camera)
{
    if (camera == m_camera)
        return;
    m_camera = camera;
    emit cameraChanged();
    if (m_active)
        restart();
}

void FaceTracker::setMirror(bool mirror)
{
    if (mirror == m_mirror)
        return;
    m_mirror = mirror;
    emit mirrorChanged();
}

void FaceTracker::setLedLevel(int level)
{
    level = qBound(0, level, 100);
    if (level == m_ledLevel)
        return;
    m_ledLevel = level;
    m_cam->setLedLevel(level);
    emit ledLevelChanged();
}

void FaceTracker::restart()
{
    m_reconnect.stop();
    m_socket.abort();
    m_cam->stop();
    m_remote = false;
    apply(false, 0, 0, 0, 0);
    m_seen.invalidate();
    if (!m_active) {
        setStatus(QString(), QString());
        return;
    }
    startCamera(false);
    if (!m_server.isEmpty())
        connectServer();
}

void FaceTracker::startCamera(bool stream)
{
    std::string error;
    bool ok;
    if (stream) {
        ok = m_cam->startStream(m_camera, [this](std::vector<unsigned char> &&jpeg, int, int) {
            QByteArray data(4 + int(jpeg.size()), Qt::Uninitialized);
            std::memcpy(data.data() + 4, jpeg.data(), jpeg.size());
            QMetaObject::invokeMethod(this, [this, data]() mutable { sendFrame(data); }, Qt::QueuedConnection);
        }, &error);
    } else {
        ok = m_cam->start(m_camera, [this](const FaceCamera::Result &r) {
            QMetaObject::invokeMethod(this, [this, r] {
                if (!m_remote)
                    apply(r.found, r.x, r.y, r.size, r.rate);
            }, Qt::QueuedConnection);
        }, &error);
    }
    if (ok) {
        m_retries = 0;
        setStatus(QStringLiteral("running"), QString());
        if (stream)
            m_cam->requestFrame();
    } else if (error == FaceCamera::kBusy && m_retries < kRetries) {
        m_retries++;
        QTimer::singleShot(kRetryMs, this, [this, stream] {
            if (m_active && m_remote == stream && m_status != QStringLiteral("running"))
                startCamera(stream);
        });
    } else {
        m_retries = 0;
        std::fprintf(stderr, "[face] cannot start camera %d: %s\n", m_camera, error.c_str());
        setStatus(QStringLiteral("error"), QString::fromStdString(error));
    }
}

void FaceTracker::connectServer()
{
    if (!m_active || m_server.isEmpty() || m_socket.state() != QAbstractSocket::UnconnectedState)
        return;
    m_socket.open(QUrl(m_server));
}

void FaceTracker::serverMessage(const QString &text)
{
    const QJsonObject msg = QJsonDocument::fromJson(text.toUtf8()).object();
    const QString type = msg.value(QStringLiteral("type")).toString();
    if (type == QStringLiteral("ready")) {
        std::fprintf(stderr, "[face] connected to %s\n", qPrintable(m_server));
        m_remote = true;
        m_sent.clear();
        m_stats.start();
        m_results = 0;
        m_rttSum = m_serverSum = 0;
        m_cam->stop();
        setStatus(QString(), QString());
        startCamera(true);
        emit statusChanged();
        return;
    }
    if (type != QStringLiteral("faces") || !m_remote)
        return;

    const quint32 seq = quint32(msg.value(QStringLiteral("seq")).toInteger());
    const auto sent = m_sent.find(seq);
    if (sent != m_sent.end()) {
        m_latency = qreal(m_clock.elapsed() - sent.value());
        m_sent.erase(sent);
    }
    m_results++;
    m_rttSum += m_latency;
    m_serverSum += msg.value(QStringLiteral("ms")).toDouble();

    QJsonObject best;
    double bestArea = 0;
    for (const QJsonValue &v : msg.value(QStringLiteral("faces")).toArray()) {
        const QJsonObject f = v.toObject();
        const double area = f.value(QStringLiteral("w")).toDouble() * f.value(QStringLiteral("h")).toDouble();
        if (area > bestArea) {
            bestArea = area;
            best = f;
        }
    }
    if (m_stats.elapsed() >= kStatsMs) {
        const double secs = m_stats.elapsed() / 1000.0;
        m_remoteRate = m_results / secs;
        std::fprintf(stderr, "[face] remote: %.1f results/s, round trip %.0f ms, server %.0f ms\n", m_remoteRate, m_rttSum / qMax(1, m_results), m_serverSum / qMax(1, m_results));
        m_stats.restart();
        m_results = 0;
        m_rttSum = m_serverSum = 0;
    } else if (m_remoteRate == 0 && m_stats.elapsed() > 1000) {
        m_remoteRate = m_results / (m_stats.elapsed() / 1000.0);
    }
    if (bestArea > 0) {
        const double x = best.value(QStringLiteral("x")).toDouble(), y = best.value(QStringLiteral("y")).toDouble();
        const double w = best.value(QStringLiteral("w")).toDouble(), h = best.value(QStringLiteral("h")).toDouble();
        apply(true, (x + w / 2) * 2 - 1, 1 - (y + h / 2) * 2, w, m_remoteRate);
    } else {
        apply(false, 0, 0, 0, m_remoteRate);
    }
    m_cam->requestFrame();
}

void FaceTracker::sendFrame(QByteArray &data)
{
    if (!m_remote || m_socket.state() != QAbstractSocket::ConnectedState)
        return;
    if (!m_clock.isValid())
        m_clock.start();
    const quint32 seq = ++m_seq;
    qToLittleEndian<quint32>(seq, data.data());
    m_sent.insert(seq, m_clock.elapsed());
    m_socket.sendBinaryMessage(data);
}

void FaceTracker::serverLost()
{
    if (m_remote)
        std::fprintf(stderr, "[face] lost the server (%s)\n", qPrintable(m_socket.errorString()));
    const bool wasRemote = m_remote;
    m_remote = false;
    if (!m_active)
        return;
    if (wasRemote) {
        m_cam->stop();
        apply(false, 0, 0, 0, 0);
        setStatus(QString(), QString());
        startCamera(false);
        emit statusChanged();
    }
    m_reconnect.start();
}

void FaceTracker::apply(bool found, qreal x, qreal y, qreal size, qreal rate)
{
    bool show = m_found;
    if (found) {
        if (!m_found) {
            m_fx.ready = m_fy.ready = false;
            m_filterClock.invalidate();
        }
        const double dt = m_filterClock.isValid() ? m_filterClock.nsecsElapsed() / 1e9 : 0.0;
        m_filterClock.start();
        m_seen.start();
        m_target = QPointF(m_fx.filter(m_mirror ? -x : x, dt), m_fy.filter(y, dt));
        m_targetVelocity = QPointF(m_fx.dx, m_fy.dx);
        m_sinceResult.start();
        if (!m_found) {
            m_point = m_target;
            m_vx = m_vy = 0;
            m_glideClock.start();
            m_glide.start();
        }
        show = true;
        m_size = size;
    } else if (!m_seen.isValid() || m_seen.elapsed() > kHoldMs) {
        show = false;
    }
    if (show != m_found)
        std::fprintf(stderr, show ? "[face] found at %.2f, %.2f (size %.2f, %.1f/s, %s)\n" : "[face] lost (%.2f, %.2f, size %.2f, %.1f/s, %s)\n", m_point.x(), m_point.y(), m_size, rate, m_remote ? "remote" : "local");
    if (!show)
        m_glide.stop();
    m_found = show;
    m_rate = rate;
    emit faceChanged();
}

void FaceTracker::glide()
{
    const double dt = qMax(0.001, m_glideClock.nsecsElapsed() / 1e9);
    m_glideClock.start();
    const double ahead = qMin(kPredictMaxS, m_sinceResult.isValid() ? m_sinceResult.nsecsElapsed() / 1e9 : 0.0);
    const double tx = qBound(-1.0, m_target.x() + m_targetVelocity.x() * ahead, 1.0);
    const double ty = qBound(-1.0, m_target.y() + m_targetVelocity.y() * ahead, 1.0);
    m_point = QPointF(smoothDamp(m_point.x(), tx, m_vx, kGlideSmoothS, dt), smoothDamp(m_point.y(), ty, m_vy, kGlideSmoothS, dt));
    emit faceChanged();
}

void FaceTracker::setStatus(const QString &status, const QString &error)
{
    if (status == m_status && error == m_error)
        return;
    m_status = status;
    m_error = error;
    emit statusChanged();
}
