// Live2D 모델을 Qt Quick 화면에 그리는 QML 항목 `Live2DView` (QML 모듈 `Live2D`).
// Cubism Core(독점 라이선스, 저장소에 넣지 않음)와 Cubism Native Framework(공개 라이선스)의 OpenGL ES 렌더러로 그린다.
// `QQuickFramebufferObject`라서 Qt Quick이 OpenGL(ES) 백엔드로 돌 때만 쓸 수 있다(덱은 Mesa panfrost의 GLES).
//
// 속성
//   source  모델 설정 파일(`*.model3.json`)의 로컬 경로. 바꾸면 모델을 다시 읽는다.
//   status  "" (모델 없음), "loading", "ready", "error"
//   error   마지막으로 읽지 못한 이유(`status`가 "error"일 때)
//   look    시선 목표(-1~1, 항목 중앙이 0, 위쪽이 +y). 고개·몸·눈동자가 따라간다(`CubismLook`).
//   zoom    모델 크기 배율(1이면 모델 캔버스 높이를 항목 높이에 맞춘다).
//   offsetY 모델을 위아래로 옮기는 양(항목 높이의 절반이 1, 위쪽이 +).
//   maxFps  초당 최대 프레임(기본 30). 0이면 화면 주사율대로 그린다. 모델이 있는 동안 이 간격으로 다시 그린다.
//   fps, stats  렌더 스레드가 1초마다 알려 주는 측정값(초당 프레임, 업데이트/그리기 시간, 메모리).
//   expressions  모델의 표정 목록 `[{name, file}]`. 모델 폴더의 `*.exp3.json`을 모두 읽고, 이름은 VTube Studio 설정(`*.vtube.json`의 단축키 이름)이나
//                모델 설정(`*.model3.json`의 Expressions)에서, 없으면 파일 이름에서 가져온다.
//   expression   지금 표정의 파일 이름(`expressions`의 `file`). 빈 문자열이면 표정을 지운다. 바꾸면 이전 표정이 서서히 빠지고 새 표정이 들어온다.
//   mood      얼굴의 기분: "happy", "excited", "love", "sad", "angry", "surprised", "gloomy", "shy", "thinking"(빈 문자열이면 평소 얼굴).
//             대부분의 모델이 쓰는 표준 파라미터(입꼬리 `ParamMouthForm`, 눈웃음 `ParamEye?Smile`, 눈썹 `ParamBrow?Y`/`Form`, 입 벌림, 볼)를
//             기분마다 정한 만큼 더한다. 표정 파일과 함께 쓰며, 바꾸면 약 0.3초에 걸쳐 옮겨 간다. 모델에 없는 파라미터는 무시된다.
//   move(move)     몸짓을 한다(`{name, dir, amount, speed, repeat, hold}`, 어시스턴트 서버의 `[move: ...]` 태그를 읽은 형식, `tags.parse_move`).
//                  머리·몸: look·turn(left/right/up/down), tilt(left/right), lean(forward/back/left/right), nod, shake, bounce, sway, sigh, giggle
//                  얼굴: wink(left/right), blink, close_eyes, squint, smile, pout, puff, tongue, gasp
//                  `amount`(0.1~1, 기본 0.7)는 세기, `speed`(slow/normal/fast)는 빠르기, `repeat`(1~4)은 반복하는 몸짓의 횟수,
//                  `hold`(초)는 자세 몸짓을 유지하는 시간이다. 방향은 화면을 보는 사람 기준이다. 머리·몸 줄과 얼굴 줄은 함께 움직이고,
//                  같은 줄의 몸짓은 차례로 한다. 모델에 모션 파일이 없어도 되도록 표준 파라미터(머리·몸 각도, 눈, 눈썹, 입)를 직접 움직이며,
//                  표준 이름이 없는 것(혀, 볼 부풀리기, 입 오므리기, 눈 찌푸리기)은 모델의 `*.cdi3.json` 표시 이름으로 찾는다.
//                  물리보다 먼저 적용해 머리카락도 따라 흔들린다.
//   gesture(name)  예전 고개 동작(`move({name})`과 같다): "nod", "shake", "tilt", "bounce"
// 모델 읽기는 수 초가 걸리므로(큰 PNG 디코딩) GL이 필요 없는 부분(설정·moc3·물리 읽기, 텍스처 디코딩)은 별도 스레드에서 하고,
// 끝나면 렌더 스레드가 렌더러를 만들고 텍스처를 올린다. 그동안 UI는 멈추지 않는다.
// 모델을 읽으면 눈 깜빡임, 호흡, 물리, 시선 추적을 켠다. 표정은 `expression`, 몸짓은 `move()`로 재생한다. 모션 파일은 아직 재생하지 않는다.
// 배경은 투명하게 지우므로 항목 뒤의 화면이 그대로 보인다.
#pragma once

#include <QPointF>
#include <QQuickFramebufferObject>
#include <QString>
#include <QTimer>
#include <QVariantList>
#include <QVariantMap>

class Live2DView : public QQuickFramebufferObject
{
    Q_OBJECT
    Q_PROPERTY(QString source READ source WRITE setSource NOTIFY sourceChanged)
    Q_PROPERTY(QPointF look READ look WRITE setLook NOTIFY lookChanged)
    Q_PROPERTY(qreal zoom READ zoom WRITE setZoom NOTIFY zoomChanged)
    Q_PROPERTY(qreal offsetY READ offsetY WRITE setOffsetY NOTIFY offsetYChanged)
    Q_PROPERTY(qreal maxFps READ maxFps WRITE setMaxFps NOTIFY maxFpsChanged)
    Q_PROPERTY(QString status READ status NOTIFY statusChanged)
    Q_PROPERTY(QString error READ error NOTIFY statusChanged)
    Q_PROPERTY(qreal fps READ fps NOTIFY statsChanged)
    Q_PROPERTY(QString stats READ stats NOTIFY statsChanged)
    Q_PROPERTY(QVariantList expressions READ expressions NOTIFY expressionsChanged)
    Q_PROPERTY(QString expression READ expression WRITE setExpression NOTIFY expressionChanged)
    Q_PROPERTY(QString mood READ mood WRITE setMood NOTIFY moodChanged)

public:
    explicit Live2DView(QQuickItem *parent = nullptr);
    Renderer *createRenderer() const override;

    QString source() const { return m_source; }
    void setSource(const QString &source);
    QPointF look() const { return m_look; }
    void setLook(const QPointF &look);
    qreal zoom() const { return m_zoom; }
    void setZoom(qreal zoom);
    qreal offsetY() const { return m_offsetY; }
    void setOffsetY(qreal offsetY);
    qreal maxFps() const { return m_maxFps; }
    void setMaxFps(qreal maxFps);
    QString status() const { return m_status; }
    QString error() const { return m_error; }
    qreal fps() const { return m_fps; }
    QString stats() const { return m_stats; }
    QVariantList expressions() const { return m_expressions; }
    QString expression() const { return m_expression; }
    void setExpression(const QString &expression);
    QString mood() const { return m_mood; }
    void setMood(const QString &mood);
    /// 몸짓 하나를 한다(위 `move`). 모르는 이름은 무시한다. 렌더 스레드가 다음 프레임에 가져간다(16개까지 쌓아 둔다).
    Q_INVOKABLE void move(const QVariantMap &move);
    /// 예전 고개 동작(`nod`, `shake`, `tilt`, `bounce`)을 한 번 한다.
    Q_INVOKABLE void gesture(const QString &name);
    /// 쌓인 몸짓을 꺼낸다(렌더 스레드의 synchronize가 부른다).
    QVariantList takeMoves();
    /// 렌더 스레드가 읽은 모델의 표정 목록을 GUI 스레드로 넘길 때 부른다(큐 연결로 호출된다).
    Q_INVOKABLE void reportExpressions(const QVariantList &expressions);

    /// 렌더 스레드가 측정값을 GUI 스레드로 넘길 때 부른다(큐 연결로 호출된다).
    Q_INVOKABLE void report(qreal fps, const QString &stats);
    /// 렌더 스레드가 읽기 상태를 GUI 스레드로 넘길 때 부른다(큐 연결로 호출된다).
    Q_INVOKABLE void reportStatus(const QString &status, const QString &error);

    /// Framework가 셰이더 파일을 찾을 폴더. 플러그인이 등록될 때 자기 폴더 아래 `shaders`로 정한다.
    static void setShaderDir(const QString &dir);

signals:
    void sourceChanged();
    void lookChanged();
    void zoomChanged();
    void offsetYChanged();
    void maxFpsChanged();
    void statusChanged();
    void statsChanged();
    void expressionsChanged();
    void expressionChanged();
    void moodChanged();

private:
    QString m_source;
    QString m_status;
    QString m_error;
    QPointF m_look;
    qreal m_zoom = 1.0;
    qreal m_offsetY = 0.0;
    qreal m_maxFps = 30.0;
    QTimer m_tick;

    void retime();
    qreal m_fps = 0.0;
    QString m_stats;
    QVariantList m_expressions;
    QString m_expression;
    QString m_mood;
    QVariantList m_moves;
};
