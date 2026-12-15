// 어시스턴트 서버의 대화 이벤트를 받는 QML 항목 `AssistantLink`(QML 모듈 `Live2D`). 어시스턴트 모드 화면(`shell/Live2DStage`)이 모델의 표정과 동작을 바꾸는 데 쓴다.
// 서버 주소와 토큰은 `FaceTracker`와 같은 설정 파일(`/etc/tossfront/assistant.json`, 환경 변수 `TOSS_ASSISTANT_CONFIG`로 바꿀 수 있다)에서 읽는다.
// 얼굴 추적과는 따로 `role: "stage"`로 접속하므로 얼굴 추적을 꺼도 표정은 바뀐다. 끊기면 3초 뒤 다시 접속한다. 서버 프로토콜은
// `src/server/assistant/toss_assistant.py` 머리 주석에 있다.
//
// 속성
//   active     켜 두면 서버에 붙어 있는다(끄면 연결을 끊는다).
//   server     설정된 서버 주소(없으면 "", 그러면 접속하지 않는다)
//   connected  서버에 붙어 인증을 마쳤는지
//   replying   서버가 답을 만들고 있는지
//   text       마지막 답의 글(태그와 메모를 지운 것). 답을 만드는 동안 글자 조각이 오는 대로 늘어나며, 새 답이 시작되면 비운다
//   translation  마지막 답의 음성 번역(서버의 음성 언어를 골랐을 때 목소리로 읽는 말). 문장마다 이어 붙으며, 새 답이 시작되면 비운다
// 시그널
//   emotion(emotion, gesture)  답에 감정·동작 태그가 나왔다(감정: neutral, happy, sad, angry, surprised, love, excited, gloomy, shy, thinking.
//                              동작: nod, shake, tilt, bounce. 없으면 빈 문자열)
//   replyStarted(), replyEnded()  답 만들기의 시작과 끝
#pragma once

#include <QObject>
#include <QString>
#include <QTimer>
#include <QWebSocket>

class AssistantLink : public QObject
{
    Q_OBJECT
    Q_PROPERTY(bool active READ active WRITE setActive NOTIFY activeChanged)
    Q_PROPERTY(QString server READ server CONSTANT)
    Q_PROPERTY(bool connected READ connected NOTIFY connectedChanged)
    Q_PROPERTY(bool replying READ replying NOTIFY replyingChanged)
    Q_PROPERTY(QString text READ text NOTIFY textChanged)
    Q_PROPERTY(QString translation READ translation NOTIFY translationChanged)

public:
    explicit AssistantLink(QObject *parent = nullptr);
    ~AssistantLink() override;

    bool active() const { return m_active; }
    void setActive(bool active);
    QString server() const { return m_server; }
    bool connected() const { return m_connected; }
    bool replying() const { return m_replying; }
    QString text() const { return m_text; }
    QString translation() const { return m_translation; }

signals:
    void activeChanged();
    void connectedChanged();
    void replyingChanged();
    void textChanged();
    void translationChanged();
    void emotion(const QString &emotion, const QString &gesture);
    void replyStarted();
    void replyEnded();

private:
    void open();
    void message(const QString &text);
    void lost();
    void setConnected(bool connected);
    void setReplying(bool replying);
    void setText(const QString &text);
    void setTranslation(const QString &translation);

    bool m_active = false;
    bool m_connected = false;
    bool m_replying = false;
    QString m_text;
    QString m_translation;
    QString m_server;
    QString m_token;
    QWebSocket m_socket;
    QTimer m_reconnect;
};
