// 어시스턴트 서버의 대화 이벤트를 받는 QML 항목 `AssistantLink`(QML 모듈 `Live2D`). 어시스턴트 모드 화면(`shell/Live2DStage`)이 모델의 표정과 동작을 바꾸고
// 자막을 띄우는 데 쓴다.
// 서버 주소와 토큰은 `FaceTracker`와 같은 설정 파일(`/etc/tossfront/assistant.json`, 환경 변수 `TOSS_ASSISTANT_CONFIG`로 바꿀 수 있다)에서 읽는다.
// 얼굴 추적과는 따로 `role: "stage"`로 접속하므로 얼굴 추적을 꺼도 표정은 바뀐다. 끊기면 3초 뒤 다시 접속한다. 서버 프로토콜은
// `src/server/assistant/toss_assistant.py` 머리 주석에 있다.
//
// 자막: 답이 시작되면 그 답의 사용자 말(`user`)을 알고, 답을 목소리로 읽는지(`voice`, PC의 커넥터가 음성을 켰는지)에 따라 자막(`caption`)을 정한다.
//   목소리로 읽지 않으면 답의 글 조각이 오는 대로 늘어난다(예전 방식).
//   목소리로 읽으면 서버가 보낸 문장별 자막 줄(`line`)을 그 문장의 소리가 실제로 들리기 시작할 때(`playback` start) 이어 붙인다.
//   답이 끝났고(`reply_end`의 `lines`) 모든 문장의 소리가 다 들렸으면(`playback` end) `spokenDone`을 낸다.
//
// 속성
//   active     켜 두면 서버에 붙어 있는다(끄면 연결을 끊는다).
//   server     설정된 서버 주소(없으면 "", 그러면 접속하지 않는다)
//   connected  서버에 붙어 인증을 마쳤는지
//   replying   서버가 답을 만들고 있는지
//   text       마지막 답의 글(태그와 메모를 지운 것). 답을 만드는 동안 글자 조각이 오는 대로 늘어나며, 새 답이 시작되면 비운다
//   translation  마지막 답의 음성 번역(서버의 음성 언어를 골랐을 때 목소리로 읽는 말). 문장마다 이어 붙으며, 새 답이 시작되면 비운다
//   user       마지막 답의 사용자 말
//   voice      마지막 답을 목소리로 읽는지
//   speaking   목소리로 읽는 답의 소리가 아직 다 끝나지 않았는지
//   waiting    답을 기다리는 중이라 보여 줄 자막이 아직 없는지(진행 중 표시를 띄울 때)
//   caption, captionTranslation  지금 보여 줄 자막과 그 음성 번역(위 "자막")
// 시그널
//   emotion(emotion, gesture, moves)  답에 감정 태그나 몸짓이 나왔다(감정: neutral, happy, sad, angry, surprised, love, excited, gloomy, shy, thinking.
//                              없으면 빈 문자열. `moves`는 몸짓 목록 `[{name, dir, amount, speed, repeat, hold}]`(`Live2DView.move`),
//                              `gesture`는 예전 서버가 보내는 고개 동작 이름). 목소리로 읽는 답이면 그 태그 뒤 첫 문장의 소리가 들리기 시작할 때 낸다
//                              (문장 뒤에 남은 것은 다 읽은 뒤). 목소리로 읽지 않으면 받는 즉시 낸다.
//   replyStarted(), replyEnded()  답 만들기의 시작과 끝
//   spokenDone()  목소리로 읽는 답의 마지막 문장까지 다 들렸다
#pragma once

#include <QJsonObject>
#include <QMap>
#include <QVariantList>
#include <QObject>
#include <QSet>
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
    Q_PROPERTY(QString user READ user NOTIFY captionChanged)
    Q_PROPERTY(bool voice READ voice NOTIFY captionChanged)
    Q_PROPERTY(bool speaking READ speaking NOTIFY captionChanged)
    Q_PROPERTY(bool waiting READ waiting NOTIFY captionChanged)
    Q_PROPERTY(QString caption READ caption NOTIFY captionChanged)
    Q_PROPERTY(QString captionTranslation READ captionTranslation NOTIFY captionChanged)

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
    QString user() const { return m_user; }
    bool voice() const { return m_voice; }
    bool speaking() const { return m_voice && !m_done; }
    bool waiting() const { return (m_replying || speaking()) && caption().isEmpty(); }
    QString caption() const;
    QString captionTranslation() const;

signals:
    void activeChanged();
    void connectedChanged();
    void replyingChanged();
    void textChanged();
    void translationChanged();
    void captionChanged();
    void emotion(const QString &emotion, const QString &gesture, const QVariantList &moves);
    void replyStarted();
    void replyEnded();
    void spokenDone();

private:
    struct Line {
        QString text;
        QString translation;
    };

    void open();
    void message(const QString &text);
    void lost();
    void setConnected(bool connected);
    void setReplying(bool replying);
    void setText(const QString &text);
    void setTranslation(const QString &translation);
    void checkDone();
    void feel(const QJsonObject &msg);
    void release(int upTo);

    bool m_active = false;
    bool m_connected = false;
    bool m_replying = false;
    QString m_text;
    QString m_translation;
    QString m_user;
    bool m_voice = false;
    bool m_done = true;
    qint64 m_reply = -1;
    int m_lines = -1;
    QMap<int, Line> m_captionLines;
    QSet<int> m_started;
    QSet<int> m_ended;
    QMultiMap<int, QJsonObject> m_moods;
    QString m_server;
    QString m_token;
    QWebSocket m_socket;
    QTimer m_reconnect;
};
