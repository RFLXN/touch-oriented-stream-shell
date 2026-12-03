// 설정의 카드 화면: 등록한 마그네틱 카드와 NFC 태그 목록. 카드를 인식하면 연결한 PC의 명령을 실행한다(데몬의 `cards/`).
// `ADD CARD`를 누르면 `add` 시그널(등록 화면 `CardAddPage`), 항목을 누르면 `forget` 시그널(삭제 확인은 상위의 확인 다이얼로그)을 발생시킨다.
// 리더(결제 칩)에 연결하지 못했으면 목록 위에 사유를 보여 준다.
import QtQuick
import "../kit"

Item {
    id: root
    property var cards: ({ ready: false, error: "", cards: [] })
    property var hosts: []
    signal add()
    signal forget(var card)

    readonly property var gone: ({ id: "", kind: "", name: "", hint: "", host: "", command: "" })

    function target(card) {
        for (const h of hosts) {
            if (h.id !== card.host)
                continue
            for (const c of (h.commands || []))
                if (c.id === card.command)
                    return h.name + " · " + c.name
            return h.name + (h.connected ? " · command removed" : " · not connected")
        }
        return "PC removed"
    }

    Txt {
        id: status
        visible: !root.cards.ready
        x: 14
        width: parent.width - 28
        wrapMode: Text.WordWrap
        text: "Card reader not ready" + (root.cards.error ? ": " + root.cards.error : "")
        color: Theme.indicatorRed
        font.pixelSize: Theme.fBody
    }

    SettingsList {
        id: list
        anchors { fill: parent; topMargin: status.visible ? status.height + 16 : 0 }
        label: "CARDS AND TAGS"
        keyText: "ADD CARD"
        keyWidth: 170
        keyEnabled: !!root.cards.ready
        onKeyTapped: root.add()
        emptyText: "No cards yet. Press ADD CARD, then swipe a magnetic card or hold an NFC tag to the deck."
        rows: root.cards.cards || []
        delegate: SettingsRow {
            required property int index
            readonly property var info: list.rows[index] || root.gone
            width: list.width
            divider: index < list.count - 1
            title: info.name
            note: (info.kind === "nfc" ? "NFC tag" : "Magnetic card") + (info.hint ? " " + info.hint : "") + " · " + root.target(info)
            onTapped: root.forget(info)
        }
    }
}
