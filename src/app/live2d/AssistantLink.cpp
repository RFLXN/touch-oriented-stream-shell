// `AssistantLink` 구현: 설정 파일 읽기, WebSocket 접속과 hello(`role: "stage"`), 이벤트를 시그널로 바꾸기, 재생에 맞춘 자막 정하기, 끊기면 다시 접속하기.
#include "AssistantLink.hpp"

#include <QFile>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QStringList>
#include <QUrl>

#include <climits>
#include <cstdio>

namespace {

constexpr int kReconnectMs = 3000;

}

AssistantLink::AssistantLink(QObject *parent)
    : QObject(parent)
{
    const QByteArray path = qgetenv("TOSS_ASSISTANT_CONFIG");
    QFile file(path.isEmpty() ? QStringLiteral("/etc/tossfront/assistant.json") : QString::fromLocal8Bit(path));
    if (file.open(QIODevice::ReadOnly)) {
        const QJsonObject config = QJsonDocument::fromJson(file.readAll()).object();
        m_server = config.value(QStringLiteral("server")).toString();
        m_token = config.value(QStringLiteral("token")).toString();
    }
    m_reconnect.setSingleShot(true);
    m_reconnect.setInterval(kReconnectMs);
    connect(&m_reconnect, &QTimer::timeout, this, &AssistantLink::open);
    connect(&m_socket, &QWebSocket::connected, this, [this] {
        m_socket.sendTextMessage(QString::fromUtf8(QJsonDocument(QJsonObject {
            { QStringLiteral("type"), QStringLiteral("hello") },
            { QStringLiteral("token"), m_token },
            { QStringLiteral("role"), QStringLiteral("stage") },
        }).toJson(QJsonDocument::Compact)));
    });
    connect(&m_socket, &QWebSocket::textMessageReceived, this, &AssistantLink::message);
    connect(&m_socket, &QWebSocket::disconnected, this, &AssistantLink::lost);
}

AssistantLink::~AssistantLink()
{
    m_reconnect.stop();
    m_socket.abort();
}

void AssistantLink::setActive(bool active)
{
    if (active == m_active)
        return;
    m_active = active;
    emit activeChanged();
    if (active) {
        open();
    } else {
        m_reconnect.stop();
        m_socket.abort();
        setConnected(false);
        setReplying(false);
    }
}

void AssistantLink::open()
{
    if (!m_active || m_server.isEmpty() || m_socket.state() != QAbstractSocket::UnconnectedState)
        return;
    m_socket.open(QUrl(m_server));
}

void AssistantLink::message(const QString &text)
{
    const QJsonObject msg = QJsonDocument::fromJson(text.toUtf8()).object();
    const QString type = msg.value(QStringLiteral("type")).toString();
    if (type == QStringLiteral("ready")) {
        std::fprintf(stderr, "[assistant] stage connected to %s\n", qPrintable(m_server));
        setConnected(true);
    } else if (type == QStringLiteral("stage")) {
        setReplying(msg.value(QStringLiteral("replying")).toBool());
        if (m_replying) {
            m_user = msg.value(QStringLiteral("user")).toString();
            m_voice = false;
            m_done = true;
            setText(msg.value(QStringLiteral("text")).toString());
            setTranslation(msg.value(QStringLiteral("translation")).toString());
            emit captionChanged();
        }
    } else if (type == QStringLiteral("reply_start")) {
        m_reply = msg.value(QStringLiteral("id")).toInteger(-1);
        m_user = msg.value(QStringLiteral("user")).toString();
        m_voice = msg.value(QStringLiteral("voice")).toBool();
        m_done = !m_voice;
        m_lines = -1;
        m_captionLines.clear();
        m_moods.clear();
        m_started.clear();
        m_ended.clear();
        setText(QString());
        setTranslation(QString());
        setReplying(true);
        emit captionChanged();
        emit replyStarted();
    } else if (type == QStringLiteral("reply")) {
        setText(m_text + msg.value(QStringLiteral("delta")).toString());
        if (!m_voice)
            emit captionChanged();
    } else if (type == QStringLiteral("reply_end")) {
        m_lines = msg.value(QStringLiteral("lines")).toInt(0);
        setReplying(false);
        emit captionChanged();
        emit replyEnded();
        checkDone();
    } else if (type == QStringLiteral("emotion")) {
        const int index = msg.value(QStringLiteral("index")).toInt();
        if (m_voice && !m_done && msg.value(QStringLiteral("id")).toInteger(-1) == m_reply && !m_started.contains(index))
            m_moods.insert(index, msg);
        else
            feel(msg);
    } else if (type == QStringLiteral("translation")) {
        const QString piece = msg.value(QStringLiteral("text")).toString().trimmed();
        if (!piece.isEmpty())
            setTranslation(m_translation.isEmpty() ? piece : m_translation + QLatin1Char(' ') + piece);
        if (!m_voice)
            emit captionChanged();
    } else if (type == QStringLiteral("line")) {
        if (msg.value(QStringLiteral("id")).toInteger(-1) != m_reply)
            return;
        const int index = msg.value(QStringLiteral("index")).toInt();
        m_captionLines.insert(index, { msg.value(QStringLiteral("text")).toString().trimmed(), msg.value(QStringLiteral("translation")).toString().trimmed() });
        if (m_started.contains(index))
            emit captionChanged();
    } else if (type == QStringLiteral("playback")) {
        if (!m_voice || msg.value(QStringLiteral("id")).toInteger(-1) != m_reply)
            return;
        const int index = msg.value(QStringLiteral("index")).toInt();
        if (msg.value(QStringLiteral("state")).toString() == QStringLiteral("start")) {
            m_started.insert(index);
            release(index);
            emit captionChanged();
        } else {
            m_started.insert(index);
            m_ended.insert(index);
            checkDone();
        }
    }
}

QString AssistantLink::caption() const
{
    if (!m_voice)
        return m_text.trimmed();
    QStringList parts;
    for (auto it = m_captionLines.cbegin(); it != m_captionLines.cend(); ++it) {
        if (m_started.contains(it.key()) && !it->text.isEmpty())
            parts.append(it->text);
    }
    return parts.join(QLatin1Char(' '));
}

QString AssistantLink::captionTranslation() const
{
    if (!m_voice)
        return m_translation;
    QStringList parts;
    for (auto it = m_captionLines.cbegin(); it != m_captionLines.cend(); ++it) {
        if (m_started.contains(it.key()) && !it->translation.isEmpty())
            parts.append(it->translation);
    }
    return parts.join(QLatin1Char(' '));
}

void AssistantLink::checkDone()
{
    if (!m_voice || m_done || m_lines < 0 || m_ended.size() < m_lines)
        return;
    m_done = true;
    release(INT_MAX);
    emit captionChanged();
    emit spokenDone();
}

void AssistantLink::feel(const QJsonObject &msg)
{
    emit emotion(msg.value(QStringLiteral("emotion")).toString(), msg.value(QStringLiteral("gesture")).toString(),
                 msg.value(QStringLiteral("moves")).toArray().toVariantList());
}

void AssistantLink::release(int upTo)
{
    while (!m_moods.isEmpty() && m_moods.firstKey() <= upTo)
        feel(m_moods.take(m_moods.firstKey()));
}

void AssistantLink::lost()
{
    if (m_connected)
        std::fprintf(stderr, "[assistant] stage lost the server (%s)\n", qPrintable(m_socket.errorString()));
    setConnected(false);
    setReplying(false);
    m_moods.clear();
    if (!m_done) {
        m_done = true;
        emit captionChanged();
    }
    if (m_active)
        m_reconnect.start();
}

void AssistantLink::setConnected(bool connected)
{
    if (connected == m_connected)
        return;
    m_connected = connected;
    emit connectedChanged();
}

void AssistantLink::setText(const QString &text)
{
    if (text == m_text)
        return;
    m_text = text;
    emit textChanged();
}

void AssistantLink::setTranslation(const QString &translation)
{
    if (translation == m_translation)
        return;
    m_translation = translation;
    emit translationChanged();
}

void AssistantLink::setReplying(bool replying)
{
    if (replying == m_replying)
        return;
    m_replying = replying;
    emit replyingChanged();
}
