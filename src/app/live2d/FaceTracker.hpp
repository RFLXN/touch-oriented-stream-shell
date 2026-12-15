// 앞면 카메라로 사람 얼굴을 찾는 QML 항목 `FaceTracker`(QML 모듈 `Live2D`). 카메라와 덱 안 검출은 `FaceCamera`가 맡는다.
// 어시스턴트 서버 설정(`/etc/tossfront/assistant.json`의 `server`, `token`, `rotation`(영상을 세로로 세우는 방향, 덱에서는 "cw"). 시험할 때는 환경 변수 `TOSS_ASSISTANT_CONFIG`로 다른 파일)이 있으면
// 서버(`src/server/assistant`)에 WebSocket으로 접속해 1296×972 JPEG를 보내고 결과를 받는다. 서버에 붙기 전과 끊긴 동안에는 덱 안에서 검출한다.
//
// 속성
//   active  켜면 카메라를 잡고 검출을 시작하고, 끄면 카메라를 놓는다(카메라는 켜 있는 동안에만 쓴다).
//   camera  쓸 카메라 번호(카메라 ID 이름순, 덱에서 0 = I2C 0x10 센서, 1 = 0x36 센서). 바꾸면 다시 시작한다.
//   mirror  켜면(기본) 좌우를 뒤집어 화면을 보는 사람 기준으로 알린다(사람이 화면 오른쪽에 있으면 `point.x`가 +).
//   ledLevel  카메라가 켜져 있는 동안 켜는 카메라 옆 LED의 밝기(0~100%, 기본 50, 0이면 켜지 않음). 바꾸면 바로 반영한다.
//   found   얼굴을 찾았는지. 놓친 뒤 1.5초 동안은 마지막 위치를 유지한다(잠깐 놓쳐도 시선이 튀지 않게).
//   point   얼굴 중심(-1~1, 가운데 0, 위쪽 +y, One Euro 필터로 떨림을 거르고 결과 사이를 60Hz로 이어 준 값). `Live2DView.look`에 그대로 넣을 수 있다.
//   size    얼굴 너비가 영상 너비에서 차지하는 비율
//   rate    초당 검출 횟수(원격 모드에서는 서버에서 받은 결과 수)
//   mode    "local"(덱 안 검출) 또는 "remote"(어시스턴트 서버)
//   server  설정된 어시스턴트 서버 주소(없으면 "")
//   latency 원격 모드에서 마지막 프레임의 왕복 시간(ms, 보낸 때부터 결과를 받을 때까지)
//   status  "" (꺼짐), "running", "error"
//   error   시작하지 못한 이유
#pragma once

#include <QElapsedTimer>
#include <QHash>
#include <QTimer>
#include <QWebSocket>
#include <QObject>
#include <QPointF>
#include <QString>

#include <memory>

class FaceCamera;

class FaceTracker : public QObject
{
    Q_OBJECT
    Q_PROPERTY(bool active READ active WRITE setActive NOTIFY activeChanged)
    Q_PROPERTY(int camera READ camera WRITE setCamera NOTIFY cameraChanged)
    Q_PROPERTY(bool mirror READ mirror WRITE setMirror NOTIFY mirrorChanged)
    Q_PROPERTY(int ledLevel READ ledLevel WRITE setLedLevel NOTIFY ledLevelChanged)
    Q_PROPERTY(bool found READ found NOTIFY faceChanged)
    Q_PROPERTY(QPointF point READ point NOTIFY faceChanged)
    Q_PROPERTY(qreal size READ size NOTIFY faceChanged)
    Q_PROPERTY(qreal rate READ rate NOTIFY faceChanged)
    Q_PROPERTY(QString mode READ mode NOTIFY statusChanged)
    Q_PROPERTY(QString server READ server CONSTANT)
    Q_PROPERTY(qreal latency READ latency NOTIFY faceChanged)
    Q_PROPERTY(QString status READ status NOTIFY statusChanged)
    Q_PROPERTY(QString error READ error NOTIFY statusChanged)

public:
    explicit FaceTracker(QObject *parent = nullptr);
    ~FaceTracker() override;

    bool active() const { return m_active; }
    void setActive(bool active);
    int camera() const { return m_camera; }
    void setCamera(int camera);
    bool mirror() const { return m_mirror; }
    void setMirror(bool mirror);
    int ledLevel() const { return m_ledLevel; }
    void setLedLevel(int level);
    bool found() const { return m_found; }
    QPointF point() const { return m_point; }
    qreal size() const { return m_size; }
    qreal rate() const { return m_rate; }
    QString mode() const { return m_remote ? QStringLiteral("remote") : QStringLiteral("local"); }
    QString server() const { return m_server; }
    qreal latency() const { return m_latency; }
    QString status() const { return m_status; }
    QString error() const { return m_error; }

signals:
    void activeChanged();
    void cameraChanged();
    void mirrorChanged();
    void ledLevelChanged();
    void faceChanged();
    void statusChanged();

private:
    void restart();
    void startCamera(bool stream);
    void connectServer();
    void serverMessage(const QString &text);
    void sendFrame(QByteArray &data);
    void serverLost();
    void glide();
    void apply(bool found, qreal x, qreal y, qreal size, qreal rate);
    void setStatus(const QString &status, const QString &error);

    std::unique_ptr<FaceCamera> m_cam;
    bool m_active = false;
    int m_camera = 0;
    bool m_mirror = true;
    int m_ledLevel = 50;
    bool m_found = false;
    QPointF m_point;
    qreal m_size = 0;
    qreal m_rate = 0;
    QString m_status;
    QString m_error;
    QElapsedTimer m_seen;

    struct OneEuro {
        bool ready = false;
        double x = 0;
        double dx = 0;
        double filter(double value, double dt);
    };
    OneEuro m_fx;
    OneEuro m_fy;
    QElapsedTimer m_filterClock;
    QTimer m_glide;
    QElapsedTimer m_glideClock;
    QElapsedTimer m_sinceResult;
    QPointF m_target;
    QPointF m_targetVelocity;
    double m_vx = 0;
    double m_vy = 0;
    int m_retries = 0;

    QString m_server;
    QString m_token;
    QString m_rotation;
    QWebSocket m_socket;
    QTimer m_reconnect;
    bool m_remote = false;
    QHash<quint32, qint64> m_sent;
    quint32 m_seq = 0;
    QElapsedTimer m_clock;
    QElapsedTimer m_stats;
    int m_results = 0;
    double m_rttSum = 0;
    double m_serverSum = 0;
    qreal m_latency = 0;
    qreal m_remoteRate = 0;
};
