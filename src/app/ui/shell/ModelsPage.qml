// 설정의 어시스턴트 모델 화면: 덱에 있는 Live2D 모델(`shell/ModelFolders`의 폴더) 목록. 항목을 누르면 그 모델을 어시스턴트 모드에 띄운다(`picked`).
// 고른 모델은 덱에 저장된다(`device.assistant_model`). 지금 쓰는 모델은 인디케이터가 켜진다.
// 저장된 이름이 없거나 그 폴더가 사라졌으면 이름순 첫 모델을 쓰고, 그 줄에 불이 들어온다.
import QtQuick
import "../kit"

Item {
    id: root
    property var models: []
    property string current: ""
    signal picked(string name)

    SettingsList {
        id: list
        anchors.fill: parent
        label: "LIVE2D MODELS"
        emptyText: "No Live2D model on this deck. Put a model folder in /usr/share/toss/live2d (local/device/rootfs when building the image)."
        rows: root.models
        delegate: SettingsRow {
            required property int index
            readonly property string name: list.rows[index] || ""
            width: list.width
            divider: index < list.count - 1
            title: name
            note: name === root.current ? "Shown in assistant mode" : ""
            onTapped: root.picked(name)
            Indicator {
                anchors.verticalCenter: parent.verticalCenter
                on: name === root.current
                size: 12
            }
        }
    }
}
