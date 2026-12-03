// 카드 알림: 등록한 카드를 인식해 PC에 명령을 보냈을 때(`cards.last_seq`가 바뀔 때) 화면 가운데에 카드 이름을 잠깐 띄운다
// (위젯의 디스플레이와 섞이지 않게 화면을 살짝 어둡게 덮고 켜진 인디케이터를 붙인다).
// 처음 받은 상태는 기준으로만 삼고 알리지 않는다(UI가 다시 접속할 때 지난 실행이 다시 뜨지 않게).
import QtQuick
import "../kit"

Item {
    id: root
    property var cards: ({})
    property int seen: -1
    property string name: ""

    anchors.fill: parent
    opacity: 0
    visible: opacity > 0
    Behavior on opacity { NumberAnimation { duration: 180 } }

    onCardsChanged: {
        const seq = cards.last_seq || 0
        if (seen < 0 || seq === seen) {
            seen = seq
            return
        }
        seen = seq
        let found = ""
        for (const c of (cards.cards || []))
            if (c.id === cards.last)
                found = c.name
        name = found
        opacity = 1
        hide.restart()
    }

    Timer {
        id: hide
        interval: 2500
        onTriggered: root.opacity = 0
    }

    Rectangle {
        anchors.fill: parent
        color: "black"
        opacity: 0.45
    }

    Display {
        anchors.centerIn: parent
        width: Math.min(parent.width - 80, 560)
        height: 120
        Indicator {
            anchors { left: parent.left; leftMargin: 28; verticalCenter: parent.verticalCenter }
            on: true
            size: 14
        }
        Column {
            anchors { left: parent.left; leftMargin: 60; right: parent.right; rightMargin: 24; verticalCenter: parent.verticalCenter }
            spacing: 4
            Txt {
                text: "CARD"
                color: Theme.displayDim
                font.pixelSize: Theme.fLabel
                font.bold: true
            }
            Txt {
                width: parent.width
                elide: Text.ElideRight
                text: root.name
                color: Theme.displayInk
                font.pixelSize: Theme.fTitle
                font.bold: true
            }
        }
    }
}
