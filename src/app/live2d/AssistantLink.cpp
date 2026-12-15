// `AssistantLink` 구현: 설정 파일 읽기, WebSocket 접속과 hello(`role: "stage"`), 이벤트를 시그널로 바꾸기, 끊기면 다시 접속하기.
#include "AssistantLink.hpp"

#include <QFile>
#include <QJsonDocument>
#include <QJsonObject>
#include <QUrl>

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
            setText(msg.value(QStringLiteral("text")).toString());
            setTranslation(msg.value(QStringLiteral("translation")).toString());
        }
    } else if (type == QStringLiteral("reply_start")) {
        setText(QString());
        setTranslation(QString());
        setReplying(true);
        emit replyStarted();
    } else if (type == QStringLiteral("reply")) {
        setText(m_text + msg.value(QStringLiteral("delta")).toString());
    } else if (type == QStringLiteral("reply_end")) {
        setReplying(false);
        emit replyEnded();
    } else if (type == QStringLiteral("emotion")) {
        emit emotion(msg.value(QStringLiteral("emotion")).toString(), msg.value(QStringLiteral("gesture")).toString());
    } else if (type == QStringLiteral("translation")) {
        const QString piece = msg.value(QStringLiteral("text")).toString().trimmed();
        if (!piece.isEmpty())
            setTranslation(m_translation.isEmpty() ? piece : m_translation + QLatin1Char(' ') + piece);
    }
}

void AssistantLink::lost()
{
    if (m_connected)
        std::fprintf(stderr, "[assistant] stage lost the server (%s)\n", qPrintable(m_socket.errorString()));
    setConnected(false);
    setReplying(false);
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
