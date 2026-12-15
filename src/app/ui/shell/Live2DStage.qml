// 어시스턴트 모드의 렌더러 부분(`shell/AssistantStage`가 `Loader`로 읽는다). `Live2D` 모듈을 이 파일에서만 가져온다.
// 모델은 영역 높이에 맞춰 전신이 들어오게 그린다(`zoom`, `offsetY`는 시험 모델 기준).
// 시선: 화면을 누르고 있으면 손가락 쪽, 아니면 카메라가 찾은 얼굴 쪽(`FaceTracker`, `tracking`이 켜져 있을 때), 둘 다 없으면 정면을 본다.
// 카메라가 켜져 있는 동안 오른쪽 위에 TRACKING 표시등을 켠다(얼굴을 찾으면 초록, 찾는 중이면 주황, 시작하지 못하면 빨강).
// 표정과 동작: 어시스턴트 서버가 답에서 감정·동작 태그를 찾으면(`AssistantLink.emotion`) 모델의 표정을 바꾸고 고개 동작을 한다.
//   감정에 맞는 표정은 모델의 표정 이름(`Live2DView.expressions`, VTube Studio 단축키 이름)에서 `moods`의 낱말로 찾는다. 맞는 표정이 없으면 표정을 지운다.
//   표정 파일과 함께 표준 얼굴 파라미터로 기분(`Live2DView.mood`)도 바꾼다(입꼬리, 눈웃음, 눈썹). 표정 파일이 없는 모델도 얼굴이 바뀐다.
//   태그에 동작이 없으면 감정에 따라 기본 동작(`gestures`)을 한다. 답이 끝나고 10초가 지나면 평소 얼굴로 돌아간다.
// 자막: 아래쪽 디스플레이에 이번 답의 사용자 말(오른쪽 정렬, 흐리게), 답을 기다리는 동안 진행 중 표시(점 셋), 답의 자막(`AssistantLink.caption`)을
//   차례로 보여 준다. 길면 마지막 부분이 보이도록 아래에 맞춘다. 화면을 누르면 답을 만들거나 읽는 중이 아닐 때 바로 숨긴다.
//   PC의 커넥터가 목소리로 읽으면 자막은 문장의 소리가 들리기 시작할 때마다 이어 붙고, 마지막 문장이 다 들린 뒤 2.5초가 지나면 닫는다
//   (재생 알림이 오지 않으면 답이 끝나고 60초 뒤 닫는다). 목소리로 읽지 않으면 답의 글이 오는 대로 늘어나고 답이 끝나고 10초 뒤 닫는다.
//   서버가 목소리를 다른 언어로 옮겨 읽으면(음성 언어) 그 번역(`AssistantLink.captionTranslation`)을 자막 아래에 작게 함께 보인다(`translation`이 켜져 있을 때).
//   source        모델 설정 파일 경로
//   tracking      얼굴 추적(앞면 카메라) 사용 여부
//   cameraLed     카메라가 켜져 있는 동안 켜는 카메라 옆 LED의 밝기(0~100%, `FaceTracker.ledLevel`)
//   translation   자막 아래에 음성 번역을 보일지 여부
//   status error  렌더러의 읽기 상태(`Live2DView`와 같다)
import QtQuick
import Live2D
import "../kit"

Item {
    id: root
    property alias source: view.source
    property bool tracking: false
    property int cameraLed: 50
    property bool translation: true
    readonly property string status: view.status
    readonly property string error: view.error

    property bool touching: false
    property point touchPoint: Qt.point(0, 0)

    readonly property var moods: ({
        sad: ["cry", "tear", "sad", "sob"],
        angry: ["angry", "anger", "mad"],
        love: ["heart", "love"],
        excited: ["star", "sparkl", "excite"],
        gloomy: ["gloom", "dark", "depress"],
        surprised: ["surpris", "shock"],
        shy: ["blush", "shy", "embarrass"],
        happy: ["smile", "happy", "joy", "laugh"]
    })
    readonly property var gestures: ({ happy: "bounce", excited: "bounce", thinking: "tilt", surprised: "nod" })

    function expressionFor(emotion) {
        const words = moods[emotion]
        if (!words)
            return ""
        for (const e of view.expressions) {
            const name = String(e.name).toLowerCase()
            if (words.some((w) => name.includes(w)))
                return e.file
        }
        return ""
    }
    function feel(emotion, gesture) {
        if (emotion) {
            view.expression = expressionFor(emotion)
            view.mood = emotion === "neutral" ? "" : emotion
        }
        const g = gesture || gestures[emotion] || ""
        if (g)
            view.gesture(g)
        calm.stop()
        if (!link.replying && !link.speaking)
            calm.start()
    }

    property bool captionShown: false

    AssistantLink {
        id: link
        active: true
        onEmotion: (emotion, gesture) => root.feel(emotion, gesture)
        onReplyStarted: {
            calm.stop()
            closing.stop()
            root.captionShown = true
        }
        onReplyEnded: {
            if (link.speaking)
                stalled.restart()
            else
                calm.restart()
        }
        onSpokenDone: {
            stalled.stop()
            closing.restart()
            calm.restart()
        }
    }
    Timer {
        id: calm
        interval: 10000
        onTriggered: {
            view.expression = ""
            view.mood = ""
            root.captionShown = false
        }
    }
    Timer {
        id: closing
        interval: 2500
        onTriggered: root.captionShown = false
    }
    Timer {
        id: stalled
        interval: 60000
        onTriggered: calm.restart()
    }

    FaceTracker {
        id: tracker
        active: root.tracking
        ledLevel: root.cameraLed
    }

    Live2DView {
        id: view
        anchors.fill: parent
        zoom: 1.76
        offsetY: 0.13
        look: root.touching ? root.touchPoint : tracker.found ? tracker.point : Qt.point(0, 0)
    }
    MouseArea {
        anchors.fill: parent
        function aim(m) { root.touchPoint = Qt.point(m.x / width * 2 - 1, 1 - m.y / height * 2) }
        onPressed: (m) => {
            aim(m)
            root.touching = true
            if (!link.replying && !link.speaking)
                root.captionShown = false
        }
        onPositionChanged: (m) => aim(m)
        onReleased: root.touching = false
        onCanceled: root.touching = false
    }

    Display {
        id: caption
        anchors { left: parent.left; right: parent.right; bottom: parent.bottom; margins: Theme.gridMargin }
        height: Math.min(captionColumn.implicitHeight + 32, parent.height * 0.3)
        visible: root.captionShown && (link.user !== "" || link.caption !== "")
        Column {
            id: captionColumn
            anchors { left: parent.left; right: parent.right; bottom: parent.bottom; margins: 16 }
            spacing: 6
            Txt {
                width: parent.width
                visible: link.user !== ""
                color: Theme.displayDim
                font.pixelSize: Theme.fBody
                horizontalAlignment: Text.AlignRight
                wrapMode: Text.Wrap
                maximumLineCount: 3
                elide: Text.ElideRight
                text: link.user
            }
            Row {
                visible: link.waiting
                spacing: 8
                height: 24
                Repeater {
                    model: 3
                    Rectangle {
                        required property int index
                        anchors.verticalCenter: parent.verticalCenter
                        width: 9
                        height: 9
                        radius: 4.5
                        color: Theme.displayInk
                        opacity: 0.25
                        SequentialAnimation on opacity {
                            running: link.waiting && caption.visible
                            loops: Animation.Infinite
                            PauseAnimation { duration: index * 180 }
                            NumberAnimation { to: 1; duration: 300 }
                            NumberAnimation { to: 0.25; duration: 300 }
                            PauseAnimation { duration: (2 - index) * 180 + 300 }
                        }
                    }
                }
            }
            Txt {
                width: parent.width
                visible: link.caption !== ""
                color: Theme.displayInk
                font.pixelSize: Theme.fTitle
                wrapMode: Text.Wrap
                lineHeight: 1.15
                text: link.caption
            }
            Txt {
                width: parent.width
                visible: root.translation && link.captionTranslation !== ""
                color: Theme.displayDim
                font.pixelSize: Theme.fSmall
                wrapMode: Text.Wrap
                lineHeight: 1.1
                text: link.captionTranslation
            }
        }
    }

    Row {
        anchors { right: parent.right; top: parent.top; margins: Theme.gridMargin }
        spacing: 8
        visible: tracker.active
        Indicator {
            anchors.verticalCenter: parent.verticalCenter
            on: true
            color: tracker.status === "error" ? Theme.indicatorRed : tracker.found ? Theme.indicatorGreen : Theme.indicatorAmber
            size: 10
        }
        Label {
            anchors.verticalCenter: parent.verticalCenter
            text: "TRACKING"
        }
    }
}
