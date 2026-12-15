// 스트림덱 메인 화면. 데몬(`tossd`)이 보내 주는 상태와 배치를 렌더링하고, 위젯의 호스트 액션 요청과 사용자의 배치/설정 변경을 데몬에 전달한다.
// 네이티브 코드 없이 QML만으로 작성되었으며, 데몬과는 WebSocket(JSON)으로 통신한다.
//
// 구조(`docs/03-userland-guide.md` 3.16~3.17절)
//   Main.qml   루트 윈도우. 하위 컴포넌트들을 조립하고 이벤트를 중계한다:
//                편집 모드(`editing`) 전환, 추가 메뉴 및 `Pager`에서 발생한 배치 편집을 데몬에 전송하고,
//                되돌릴 수 없는 작업은 확인 다이얼로그(`ConfirmDialog`)를 거치도록 한다(설정에서 요청한 `confirmAsked` 및
//                위젯이 들어 있는 랙 삭제 — 빈 랙과 단일 위젯은 즉시 삭제).
//                데몬 연결이 끊기면 설정 패널, 확인 다이얼로그, 편집 모드(추가 메뉴, 이름 변경 다이얼로그)를 모두 닫고 재연결 전까지 설정을 열지 않는다
//                (연결이 끊긴 동안에는 입력이 데몬으로 전달되지 않음).
//                덱에 저장된 화면 테마(`device.look`)가 바뀌어 올 때마다 `Theme`에 넣는다(같은 값이 다시 오면 무시해, 토글 직후 늦게 온 이전 값이 화면을 되돌리지 않게 한다). 처음 받기 전까지는 화면을 검게 덮어 두어
//                기본 테마가 잠깐 비쳤다가 바뀌는 일이 없게 한다(데몬이 3초 안에 답하지 않으면 기본 테마로 연다).
//                화면을 만질 때마다(맨 위의 `PointHandler`, 다른 부품의 입력을 가로채지 않는다) 데몬에 알려 자동 절전을 미룬다(`DaemonLink.active`).
//                등록한 카드를 인식해 PC 명령을 보내면 화면 가운데에 카드 이름을 잠깐 띄운다(`shell/CardNotice`).
//                화면 모드(`modes`): 덱(`deck`, 위젯 타일과 페이지 인디케이터)과 어시스턴트(`assistant`, 그 자리에 Live2D 모델, `shell/AssistantStage`).
//                상단바의 모드 버튼으로 목록(`shell/ModeMenu`)을 열어 고르며, 고른 모드는 덱에 저장되어(`device.mode`) 절전 뒤 UI가 다시 떠도 유지된다.
//                저장된 값이 목록에 없으면 덱 모드로 연다. 배치 편집은 덱 모드에서만 하므로, 설정에서 편집을 고르면 덱 모드로 돌아간다.
//                모드 목록, 설정 패널, 인터페이스 정보 시트는 한 번에 하나만 열린다.
//                어시스턴트 모델은 덱의 모델 폴더 목록(`shell/ModelFolders`) 중 설정에서 고른 것(`device.assistant_model`)이며,
//                없거나 사라졌으면 이름순 첫 모델을 쓴다. 목록과 고른 모델은 설정 패널과 어시스턴트 화면이 함께 쓴다.
//   shell/     화면 뼈대: 데몬 연결(`DaemonLink`), 상단바, 페이지/그리드(`Pager`), 랙, 위젯 슬롯(`WidgetSlot`), 설정 패널 등
//   kit/       UI 컴포넌트: 디자인 토큰(`Theme` — 용어 및 스타일 규칙 포함), 버튼, 노브, 디스플레이, 인디케이터, 위젯 프레임 등
//   widgets/   앱별 위젯 컴포넌트. 새 앱을 추가할 때 주로 작업하는 영역
import QtQuick
import "kit"
import "shell"

Window {
    id: win
    width: 800
    height: 1280
    visible: true
    visibility: Window.FullScreen
    color: "black"

    DaemonLink { id: daemon }

    property var lastLook: null

    readonly property var modes: [
        { id: "deck", name: "DECK", glyph: "deck", note: "Widgets on pages" },
        { id: "assistant", name: "ASSISTANT", glyph: "assistant", note: "Live2D character" }
    ]
    readonly property string mode: modes.some((m) => m.id === daemon.device.mode) ? daemon.device.mode : "deck"
    readonly property var modeInfo: modes.find((m) => m.id === mode)
    property bool modeOpen: false
    readonly property string assistantModel: live2dModels.pick(daemon.device.assistant_model || "")
    ModelFolders { id: live2dModels }
    function pickMode(id) {
        modeOpen = false
        if (id !== mode)
            daemon.setMode(id)
    }

    property bool editing: false
    function stopEditing() {
        adder.open = false
        rename.close()
        editing = false
        daemon.layoutTidy()
    }
    function removePlaced(target, info) {
        const held = target === "rack" && info.widgets ? info.widgets.length : 0
        if (held === 0) {
            daemon.layoutRemove(target, info.id)
            return
        }
        confirm.ask("REMOVE RACK",
                    (info.label ? "The rack " + info.label : "This rack") + " and the " + held + (held === 1 ? " widget" : " widgets")
                    + " in it will be removed. This cannot be undone.",
                    "REMOVE", () => daemon.layoutRemove(target, info.id), "")
    }
    property var idsBeforeAdd: null
    function ids(pages) {
        const out = {}
        for (const p of pages) {
            for (const r of p.racks)
                out["rack" + r.id] = true
            for (const w of p.widgets)
                out["widget" + w.id] = true
        }
        return out
    }
    Connections {
        target: daemon
        function onPagesChanged() {
            if (!win.idsBeforeAdd)
                return
            const before = win.idsBeforeAdd
            win.idsBeforeAdd = null
            for (let i = 0; i < daemon.pages.length; i++) {
                const p = daemon.pages[i]
                if (p.racks.some((r) => !before["rack" + r.id]) || p.widgets.some((w) => !before["widget" + w.id])) {
                    pager.show(i)
                    return
                }
            }
        }
        function onDeviceChanged() {
            const look = daemon.device.look
            if (!look)
                return
            const seen = win.lastLook
            if (seen && seen.dark === look.dark && seen.glass === look.glass)
                return
            win.lastLook = look
            Theme.dark = look.dark
            Theme.glass = look.glass
            Theme.settled = true
        }
        function onConnectedChanged() {
            if (daemon.connected)
                return
            settings.open = false
            win.modeOpen = false
            confirm.close()
            win.stopEditing()
        }
    }

    Item {
        id: screen
        anchors { fill: parent; margins: Theme.screenInset }

        Rectangle {
            anchors.fill: parent
            gradient: Gradient {
                GradientStop { position: 0; color: Theme.plate }
                GradientStop { position: 1; color: Theme.plateShade }
            }
        }

        TopBar {
            id: bar
            width: parent.width
            visible: !win.editing
            sys: daemon.sys
            connected: daemon.connected
            settingsOpen: settings.open
            onSettings: if (daemon.connected || settings.open) {
                win.modeOpen = false
                info.which = ""
                settings.open = !settings.open
            }
            selected: info.which
            onLinkTapped: (name) => {
                win.modeOpen = false
                info.which = (info.which === name ? "" : name)
            }
            modeGlyph: win.modeInfo.glyph
            modeOpen: win.modeOpen
            onModeMenu: if (daemon.connected || win.modeOpen) {
                settings.open = false
                info.which = ""
                win.modeOpen = !win.modeOpen
            }
        }

        Pager {
            id: pager
            anchors { top: bar.bottom; left: parent.left; right: parent.right; bottom: dots.top }
            visible: win.mode === "deck"
            link: daemon
            editing: win.editing
            onButtonAddAsked: (rack, x, y) => adder.show("button", { rack: rack, x: x, y: y })
            onMoved: (target, id, page, x, y) => daemon.layoutMove(target, id, page, x, y)
            onResized: (id, w, h) => daemon.layoutResize(id, w, h)
            onRemoved: (target, info) => win.removePlaced(target, info)
            onRenameAsked: (rack) => rename.ask(rack)
        }

        EditBar {
            visible: win.editing
            width: parent.width
            adding: adder.open
            onAdd: adder.open ? adder.open = false : adder.show("widget", null)
            onDone: win.stopEditing()
        }

        PageDots {
            id: dots
            visible: win.mode === "deck"
            anchors { bottom: parent.bottom; bottomMargin: Theme.gridMargin - 14; horizontalCenter: parent.horizontalCenter }
            count: pager.count
            current: pager.currentIndex
        }

        AssistantStage {
            anchors { top: bar.bottom; left: parent.left; right: parent.right; bottom: parent.bottom }
            active: win.mode === "assistant"
            folder: win.assistantModel ? live2dModels.folder(win.assistantModel) : ""
            faceTracking: daemon.device.face_tracking !== false
            cameraLed: daemon.device.camera_led ?? 50
            translation: daemon.device.voice_translation !== false
            searched: live2dModels.ready
        }

        LinkLost {
            anchors { fill: parent; topMargin: bar.height }
            active: !daemon.connected
        }

        SettingsPanel {
            id: settings
            anchors { top: bar.bottom; left: parent.left; right: parent.right; bottom: parent.bottom }
            link: daemon
            models: live2dModels.names
            assistantModel: win.assistantModel
            keyboardCover: keyboard.active ? keyboard.cover : 0
            onEditLayout: {
                settings.open = false
                if (win.mode !== "deck")
                    daemon.setMode("deck")
                win.editing = true
            }
            onConfirmAsked: (title, text, yes, then, color) => confirm.ask(title, text, yes, then, color)
        }

        AddPanel {
            id: adder
            anchors { top: bar.bottom; left: parent.left; right: parent.right; bottom: parent.bottom }
            catalog: daemon.catalog
            hosts: daemon.hosts
            meters: daemon.meters
            deckName: daemon.sys.host || ""
            keyboardCover: keyboard.active ? keyboard.cover : 0
            onAdded: (what, chosen) => {
                if (adder.target) {
                    daemon.layoutPut(adder.target.rack, adder.target.x, adder.target.y, what, chosen)
                } else {
                    win.idsBeforeAdd = win.ids(daemon.pages)
                    daemon.layoutAdd(what, pager.currentIndex, chosen)
                }
                adder.open = false
            }
        }

        RenameDialog {
            id: rename
            anchors.fill: parent
            onRenamed: (id, label) => daemon.layoutRename(id, label)
        }

        ConfirmDialog {
            id: confirm
            anchors.fill: parent
        }

        SpotifySheet {
            anchors.fill: parent
            link: daemon
        }

        AudioSheet {
            anchors.fill: parent
            link: daemon
        }

        VaultAsk {
            anchors.fill: parent
            link: daemon
        }

        LinkInfo {
            id: info
            anchors { top: bar.bottom; left: parent.left; right: parent.right; bottom: parent.bottom }
            sys: daemon.sys
            wifi: daemon.wifi
            connected: daemon.connected
            daemonVersion: daemon.daemonVersion
            daemonUrl: daemon.url
        }

        ModeMenu {
            anchors { top: bar.bottom; left: parent.left; right: parent.right; bottom: parent.bottom }
            modes: win.modes
            current: win.mode
            open: win.modeOpen
            onPicked: (id) => win.pickMode(id)
            onDismissed: win.modeOpen = false
        }

        CardNotice {
            cards: daemon.cards
        }

        KeyboardPanel {
            id: keyboard
            width: parent.width
        }
    }

    ScreenCorners {
        anchors.fill: parent
        color: win.color
    }

    Item {
        anchors.fill: parent
        z: 999
        PointHandler {
            onActiveChanged: if (active) daemon.active()
        }
    }

    Timer {
        interval: 3000
        running: !Theme.settled
        onTriggered: Theme.settled = true
    }
    Rectangle {
        anchors.fill: parent
        z: 1000
        visible: !Theme.settled
        color: "black"
    }
}
