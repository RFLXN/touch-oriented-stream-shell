// QML 모듈 `Live2D`의 플러그인 진입점. `Live2DView`, `FaceTracker`, `AssistantLink`를 1.0으로 등록하고, Framework 셰이더 폴더를 플러그인 파일이 있는 폴더의 `shaders`로 정한다
// (플러그인 위치는 `dladdr`로 찾는다. `QQmlExtensionPlugin::baseUrl`은 Qt 6.3부터 폐지 예정이다).
#include "AssistantLink.hpp"
#include "FaceTracker.hpp"
#include "Live2DView.hpp"

#include <QFileInfo>
#include <QQmlEngine>
#include <QQmlExtensionPlugin>

#include <dlfcn.h>

class Live2DPlugin : public QQmlExtensionPlugin
{
    Q_OBJECT
    Q_PLUGIN_METADATA(IID QQmlExtensionInterface_iid)

public:
    void registerTypes(const char *uri) override
    {
        Dl_info info {};
        if (dladdr(reinterpret_cast<void *>(&Live2DView::setShaderDir), &info) && info.dli_fname)
            Live2DView::setShaderDir(QFileInfo(QString::fromLocal8Bit(info.dli_fname)).absolutePath() + QStringLiteral("/shaders"));
        qmlRegisterType<Live2DView>(uri, 1, 0, "Live2DView");
        qmlRegisterType<FaceTracker>(uri, 1, 0, "FaceTracker");
        qmlRegisterType<AssistantLink>(uri, 1, 0, "AssistantLink");
    }
};

#include "plugin.moc"
