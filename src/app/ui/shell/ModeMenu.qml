// 모드 메뉴: 상단바의 모드 버튼을 누르면 아래로 펼쳐져 화면 모드 목록을 보여 준다(인터페이스 정보 시트처럼 커튼이 걷히듯 드러난다, `shell/DropSheet`).
// 줄을 누르면 `picked(id)`를 보내고 닫힌다. 바깥 영역을 누르거나 모드 버튼을 다시 누르면 그냥 닫힌다.
//
//   modes    모드 목록. 항목마다 `{ id, name, glyph, note }`(`Main`의 `modes`). 모드를 더하려면 이 목록에 항목만 추가한다
//   current  지금 모드의 `id`. 그 줄은 버튼이 절반 눌린 채로 있고 인디케이터가 켜진다
import QtQuick
import "../kit"

DropSheet {
    id: root
    property var modes: []
    property string current: ""
    signal picked(string id)
    signal dismissed()

    sheetHeight: list.y + list.height + 20

    behind: MouseArea {
        anchors.fill: parent
        enabled: root.open
        onClicked: root.dismissed()
    }
    front: [
        Rectangle {
            y: root.reveal
            width: parent.width
            height: 1
            color: Theme.edgeLo
        },
        Rectangle {
            y: root.reveal + 1
            width: parent.width
            height: 14
            gradient: Gradient {
                GradientStop { position: 0; color: Theme.shadow }
                GradientStop { position: 1; color: "transparent" }
            }
            opacity: 0.6
        }
    ]

    Label {
        id: heading
        x: Theme.gridMargin + 14
        y: Theme.gridMarginV
        text: "MODE"
    }
    Column {
        id: list
        x: Theme.gridMargin
        y: heading.y + heading.height + 8
        width: root.width - 2 * Theme.gridMargin
        spacing: 10

        Repeater {
            model: root.modes
            Button {
                id: row
                required property var modelData
                readonly property bool chosen: modelData.id === root.current
                width: list.width
                height: 76
                held: chosen
                onTapped: root.picked(modelData.id)

                Glyph {
                    id: icon
                    anchors { left: parent.left; leftMargin: 22; verticalCenter: parent.verticalCenter }
                    name: row.modelData.glyph
                    size: 28
                    color: row.inkColor
                }
                Column {
                    anchors { left: icon.right; leftMargin: 18; right: lamp.left; rightMargin: 12; verticalCenter: parent.verticalCenter }
                    spacing: 3
                    Txt {
                        text: row.modelData.name
                        color: row.inkColor
                        font.pixelSize: Theme.fBody
                        font.bold: true
                    }
                    Txt {
                        width: parent.width
                        elide: Text.ElideRight
                        text: row.modelData.note
                        color: row.inkColor
                        opacity: 0.7
                        font.pixelSize: Theme.fSmall
                    }
                }
                Indicator {
                    id: lamp
                    anchors { right: parent.right; rightMargin: 22; verticalCenter: parent.verticalCenter }
                    on: row.chosen
                    size: 12
                }
            }
        }
    }
}
