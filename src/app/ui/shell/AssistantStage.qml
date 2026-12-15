// 어시스턴트 모드 화면: 덱 모드에서 타일과 페이지 인디케이터가 있던 자리에 Live2D 모델을 띄운다(배경은 앞판 그대로).
//
// 모델 폴더(`folder`)는 `Main`이 정한다(설정에서 고른 모델, 없으면 이름순 첫 모델. `shell/ModelFolders`). 그 폴더의 `*.model3.json`을 읽는다.
//   folder    모델 폴더의 `file://` URL(모델이 없으면 "")
//   searched  모델 폴더 목록을 다 읽었는지(다 읽었는데 `folder`가 비어 있으면 모델이 없다고 안내한다)
//   faceTracking  앞면 카메라로 얼굴을 따라볼지(`shell/Live2DStage`에 넘긴다)
//   cameraLed     카메라가 켜져 있는 동안 켜는 카메라 옆 LED의 밝기(0~100%, `shell/Live2DStage`에 넘긴다)
//   translation   자막 아래에 음성 번역을 보일지 여부(`shell/Live2DStage`에 넘긴다)
// 렌더러(`Live2D` QML 모듈)는 `active`인 동안에만 만든다. 모드를 떠나면 모델과 텍스처 메모리를 놓는다.
// 렌더러 화면은 별도 파일(`shell/Live2DStage`)을 `Loader`로 읽어서, `Live2D` 모듈이 없는 이미지(`toss.live2d` 끔)에서도 메인 화면은 뜨고 이 자리에만 안내를 띄운다.
// 읽는 동안과 읽지 못했을 때는 가운데 디스플레이에 상태를 보여 준다.
import QtQuick
import Qt.labs.folderlistmodel
import "../kit"

Item {
    id: root
    property bool active: false
    property string folder: ""
    property bool searched: false
    property bool faceTracking: false
    property int cameraLed: 50
    property bool translation: true

    FolderListModel {
        id: files
        folder: root.folder
        nameFilters: ["*.model3.json"]
        showDirs: false
    }
    readonly property string source: files.status === FolderListModel.Ready && files.count > 0 ? files.get(0, "filePath") : ""

    Loader {
        id: stage
        anchors.fill: parent
        active: root.active && root.source !== ""
        source: "Live2DStage.qml"
        onLoaded: {
            item.source = Qt.binding(() => root.source)
            item.tracking = Qt.binding(() => root.faceTracking)
            item.cameraLed = Qt.binding(() => root.cameraLed)
            item.translation = Qt.binding(() => root.translation)
        }
    }

    readonly property string message: {
        if (!root.active)
            return ""
        if (stage.status === Loader.Error)
            return "The Live2D module is not installed on this deck"
        if (root.searched && root.folder === "")
            return "No Live2D model. Put a model folder in /usr/share/toss/live2d"
        if (root.folder !== "" && files.status === FolderListModel.Ready && files.count === 0)
            return "No *.model3.json in the chosen model folder"
        if (!stage.item || stage.item.status === "loading" || stage.item.status === "")
            return "LOADING MODEL"
        if (stage.item.status === "error")
            return "Cannot load the model: " + stage.item.error
        return ""
    }

    Display {
        anchors.centerIn: parent
        width: Math.min(parent.width - 2 * Theme.gridMargin, 520)
        height: note.implicitHeight + 40
        visible: root.message !== ""
        Txt {
            id: note
            anchors { left: parent.left; right: parent.right; margins: 20; verticalCenter: parent.verticalCenter }
            horizontalAlignment: Text.AlignHCenter
            wrapMode: Text.Wrap
            text: root.message
            color: Theme.displayInk
            font.pixelSize: Theme.fBody
            font.bold: root.message === "LOADING MODEL"
        }
    }
}
