// Live2D 모델 폴더 목록: 덱의 `/usr/share/toss/live2d/` 아래 폴더 이름을 이름순으로 모은다(폴더 하나가 모델 하나).
// 어시스턴트 화면(`shell/AssistantStage`)과 설정의 모델 화면(`shell/ModelsPage`)이 같은 목록을 쓰도록 `Main`이 하나만 만든다.
// 모델은 저작권 때문에 저장소와 공통 이미지에 넣지 않고, 기기 고유 파일처럼 `local/device/rootfs/usr/share/toss/live2d/`에 두어 userdata 이미지에 합친다.
//   names       폴더 이름 배열(이름순)
//   ready       폴더를 다 읽었는지
//   pick(name)  저장된 이름이 목록에 있으면 그 이름, 없거나 비어 있으면 첫 번째 폴더(모델이 없으면 "")
//   folder(name)  폴더의 `file://` URL
import QtQuick
import Qt.labs.folderlistmodel

Item {
    id: root
    readonly property string base: "file:///usr/share/toss/live2d"
    property var names: []
    readonly property bool ready: dirs.status === FolderListModel.Ready

    function pick(name) {
        return names.indexOf(name) >= 0 ? name : (names.length > 0 ? names[0] : "")
    }
    function folder(name) {
        return base + "/" + encodeURIComponent(name)
    }

    FolderListModel {
        id: dirs
        folder: root.base
        showFiles: false
        showDirs: true
        sortField: FolderListModel.Name
        function refresh() {
            const out = []
            for (let i = 0; i < count; i++)
                out.push(get(i, "fileName"))
            root.names = out
        }
        onCountChanged: refresh()
        onStatusChanged: refresh()
    }
}
