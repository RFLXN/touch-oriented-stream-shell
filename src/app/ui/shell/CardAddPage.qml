// 설정의 카드 등록 화면: 이 화면에 머무는 동안 데몬이 등록 대기 상태가 된다(진입과 이탈은 상위 `SettingsPanel`이 `cardLearn`으로 알린다).
// 카드를 긁거나 태그를 대면(`cards.found`) 연결된 PC에 등록된 실행 명령 목록을 보여 주고, 누른 명령으로 카드를 저장한다(`save`).
// 카드 이름은 고른 명령의 이름을 쓴다. 다른 카드를 다시 대면 그 카드로 바뀐다.
import QtQuick
import "../kit"

Item {
    id: root
    property var cards: ({ found: null })
    property var hosts: []
    signal save(var card)

    readonly property var found: cards.found || null
    readonly property var gone: ({ host: "", hostName: "", id: "", name: "" })
    readonly property var choices: {
        const out = []
        for (const h of hosts) {
            if (!h.connected || (h.caps || []).indexOf("command.run") < 0)
                continue
            for (const c of (h.commands || []))
                if (c.kind === "run")
                    out.push({ host: h.id, hostName: h.name, id: c.id, name: c.name })
        }
        return out
    }

    Column {
        id: head
        width: parent.width
        spacing: 8
        Label {
            x: 14
            text: root.found ? "CARD READ" : "WAITING FOR A CARD"
        }
        Display {
            width: parent.width
            height: 96
            glass: false
            Txt {
                anchors { fill: parent; margins: 18 }
                verticalAlignment: Text.AlignVCenter
                wrapMode: Text.WordWrap
                text: !root.found ? "Swipe a magnetic card through the reader, or hold an NFC tag to the deck."
                    : (root.found.kind === "nfc" ? "NFC tag " : "Magnetic card ") + root.found.hint + ". Pick the command it should run."
                color: Theme.displayInk
                font.pixelSize: Theme.fBody
            }
        }
    }

    SettingsList {
        id: list
        visible: !!root.found
        anchors { fill: parent; topMargin: head.height + 22 }
        label: "RUN ON A PC"
        emptyText: "No commands to run. Register one on a connected PC (toss-connector command add <name> -- <command>) and allow command.run."
        rows: root.choices
        delegate: SettingsRow {
            required property int index
            readonly property var info: list.rows[index] || root.gone
            width: list.width
            divider: index < list.count - 1
            title: info.name
            note: info.hostName
            onTapped: root.save({ id: root.found.id, name: info.name, hint: root.found.hint, host: info.host, command: info.id })
        }
    }
}
