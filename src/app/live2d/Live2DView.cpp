// `Live2DView` 구현: Cubism Framework 초기화, 모델 읽기(설정·moc3·물리·텍스처), 렌더 스레드의 업데이트와 그리기, 상태와 측정값 보고.
// Framework는 프로세스에 하나만 초기화한다(처음 그릴 때, GL 컨텍스트가 잡힌 렌더 스레드에서).
// 모델 읽기는 두 단계다: `Model::prepare`(GL 없이 할 수 있는 일, 작업 스레드)와 `Model::upload`(렌더러 생성과 텍스처 업로드, 렌더 스레드).
// 읽는 동안 렌더 스레드는 다른 모델을 만지지 않으므로(기존 모델을 먼저 지운다) Framework 전역 상태를 두 스레드가 동시에 쓰지 않는다.
// 텍스처는 Qt로 읽어 미리 곱한 알파(premultiplied)로 올리고 밉맵을 만든다(화면보다 큰 텍스처를 줄여 그릴 때 깨지지 않게).
// 다음 프레임은 렌더러가 스스로 요청하지 않고 GUI 스레드의 타이머(`maxFps` 간격)가 `update()`로 요청한다. 읽는 중에도 같은 타이머로 완료 여부를 확인한다.
// 표정은 Framework의 표정 관리자(`CubismExpressionMotionManager`)가 섞는다. 표정을 지울 때는 파라미터가 없는 빈 표정을 틀어 이전 표정이 서서히 빠지게 한다.
// 기분(`Mood`)은 표정 다음, 시선 추적 앞에서 표준 얼굴 파라미터에 더하는 값이다. 기분이 바뀌면 지금 더하는 값에서 새 값으로 부드럽게 옮겨 간다.
// 고개 동작(`Gesture`)은 시선 추적과 물리 사이에서 머리·몸 각도에 더하는 값이다. 시작할 때 0에서 출발해 끝날 때 0으로 돌아오는 곡선이라 끊기지 않는다.
#include "Live2DView.hpp"

#include <CubismFramework.hpp>
#include <CubismModelSettingJson.hpp>
#include <CubismDefaultParameterId.hpp>
#include <ICubismAllocator.hpp>
#include <Id/CubismIdManager.hpp>
#include <Math/CubismMatrix44.hpp>
#include <Math/CubismModelMatrix.hpp>
#include <Model/CubismUserModel.hpp>
#include <Motion/CubismBreathUpdater.hpp>
#include <Motion/CubismEyeBlinkUpdater.hpp>
#include <Motion/CubismExpressionMotion.hpp>
#include <Motion/CubismExpressionMotionManager.hpp>
#include <Motion/CubismExpressionUpdater.hpp>
#include <Motion/CubismLookUpdater.hpp>
#include <Motion/CubismPhysicsUpdater.hpp>
#include <Rendering/OpenGL/CubismRenderer_OpenGLES2.hpp>

#include <QElapsedTimer>
#include <QFile>
#include <QDir>
#include <QFileInfo>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QImage>
#include <QOpenGLFramebufferObject>
#include <QPointer>
#include <QQuickOpenGLUtils>

#include <chrono>
#include <cmath>
#include <map>
#include <cstdio>
#include <cstdlib>
#include <future>
#include <memory>
#include <vector>

using namespace Live2D::Cubism::Framework;

namespace {

QString g_shaderDir;

class Allocator : public ICubismAllocator
{
public:
    void *Allocate(const csmSizeType size) override { return std::malloc(size); }
    void Deallocate(void *memory) override { std::free(memory); }
    void *AllocateAligned(const csmSizeType size, const csmUint32 alignment) override
    {
        void *p = nullptr;
        const size_t a = alignment < sizeof(void *) ? sizeof(void *) : alignment;
        return posix_memalign(&p, a, size) == 0 ? p : nullptr;
    }
    void DeallocateAligned(void *memory) override { std::free(memory); }
};

csmByte *readAll(const QString &path, csmSizeInt *size)
{
    QFile f(path);
    if (!f.open(QIODevice::ReadOnly)) {
        *size = 0;
        return nullptr;
    }
    const QByteArray data = f.readAll();
    auto *out = new csmByte[data.size()];
    std::memcpy(out, data.constData(), data.size());
    *size = static_cast<csmSizeInt>(data.size());
    return out;
}

csmByte *loadShader(const std::string path, csmSizeInt *size)
{
    const QString name = QFileInfo(QString::fromStdString(path)).fileName();
    return readAll(g_shaderDir + QLatin1Char('/') + name, size);
}

void releaseBytes(csmByte *bytes) { delete[] bytes; }

void logLine(const csmChar *message) { std::fprintf(stderr, "[live2d] %s", message); }

void startFramework()
{
    static Allocator allocator;
    static CubismFramework::Option option;
    static bool started = false;
    if (started)
        return;
    option.LogFunction = logLine;
    option.LoggingLevel = CubismFramework::Option::LogLevel_Warning;
    option.LoadFileFunction = loadShader;
    option.ReleaseBytesFunction = releaseBytes;
    CubismFramework::StartUp(&allocator, &option);
    CubismFramework::Initialize();
    started = true;
}

long rssKb()
{
    QFile f(QStringLiteral("/proc/self/status"));
    if (!f.open(QIODevice::ReadOnly))
        return -1;
    for (const QByteArray &line : f.readAll().split('\n'))
        if (line.startsWith("VmRSS:"))
            return line.mid(6).trimmed().split(' ').first().toLong();
    return -1;
}

constexpr float kPi = 3.14159265f;
const char kEmptyExpression[] = R"({"Type":"Live2D Expression","FadeInTime":0.5,"FadeOutTime":0.5,"Parameters":[]})";

class Gesture : public ICubismUpdater
{
public:
    enum Kind { None, Nod, Shake, Tilt, Bounce };

    Gesture()
        : ICubismUpdater(CubismUpdateOrder_Look + 50)
    {
        CubismIdManager *ids = CubismFramework::GetIdManager();
        m_angleX = ids->GetId(DefaultParameterId::ParamAngleX);
        m_angleY = ids->GetId(DefaultParameterId::ParamAngleY);
        m_angleZ = ids->GetId(DefaultParameterId::ParamAngleZ);
        m_bodyX = ids->GetId(DefaultParameterId::ParamBodyAngleX);
        m_bodyY = ids->GetId(DefaultParameterId::ParamBodyAngleY);
        m_bodyZ = ids->GetId(DefaultParameterId::ParamBodyAngleZ);
    }

    /// 들썩임에서 모델 전체를 위로 올리는 양(모델 좌표, 그릴 때 더한다)
    float lift() const { return m_lift; }

    void start(const QString &name)
    {
        static const std::map<QString, std::pair<Kind, float>> kinds = {
            { QStringLiteral("nod"), { Nod, 1.2f } },
            { QStringLiteral("shake"), { Shake, 1.4f } },
            { QStringLiteral("tilt"), { Tilt, 2.0f } },
            { QStringLiteral("bounce"), { Bounce, 1.0f } },
        };
        const auto it = kinds.find(name);
        if (it == kinds.end())
            return;
        m_kind = it->second.first;
        m_duration = it->second.second;
        m_time = 0.0f;
    }

    void OnLateUpdate(CubismModel *model, csmFloat32 dt) override
    {
        m_lift = 0.0f;
        if (m_kind == None)
            return;
        m_time += dt;
        if (m_time >= m_duration) {
            m_kind = None;
            return;
        }
        const float p = m_time / m_duration;
        const float fade = 1.0f - p;
        switch (m_kind) {
        case Nod: {
            const float w = -std::sin(2 * kPi * 1.7f * m_time) * fade;
            model->AddParameterValue(m_angleY, 28.0f * w);
            model->AddParameterValue(m_bodyY, 6.0f * w);
            break;
        }
        case Shake: {
            const float w = std::sin(2 * kPi * 1.8f * m_time) * fade;
            model->AddParameterValue(m_angleX, 30.0f * w);
            model->AddParameterValue(m_bodyX, 6.0f * w);
            break;
        }
        case Tilt: {
            const float w = std::sin(kPi * p);
            model->AddParameterValue(m_angleZ, 26.0f * w);
            model->AddParameterValue(m_bodyZ, 8.0f * w);
            model->AddParameterValue(m_angleX, -8.0f * w);
            break;
        }
        case Bounce: {
            const float w = std::abs(std::sin(2 * kPi * 2.0f * m_time)) * fade;
            model->AddParameterValue(m_angleY, 8.0f * w);
            model->AddParameterValue(m_bodyY, 5.0f * w);
            m_lift = 0.018f * w;
            break;
        }
        case None:
            break;
        }
    }

private:
    Kind m_kind = None;
    float m_time = 0.0f;
    float m_duration = 1.0f;
    float m_lift = 0.0f;
    CubismIdHandle m_angleX, m_angleY, m_angleZ, m_bodyX, m_bodyY, m_bodyZ;
};

class Mood : public ICubismUpdater
{
public:
    Mood()
        : ICubismUpdater(CubismUpdateOrder_Expression + 10)
    {
        for (const char *name : kParams)
            m_ids.push_back(CubismFramework::GetIdManager()->GetId(name));
        m_now.assign(m_ids.size(), 0.0f);
        m_target.assign(m_ids.size(), 0.0f);
    }

    void set(const QString &mood)
    {
        static const std::map<QString, std::vector<float>> moods = {
            { QStringLiteral("happy"), { 1.0f, 0.6f, 0.6f, 0.3f, 0.3f, 0.0f, 0.0f, 0.0f, 0.0f } },
            { QStringLiteral("excited"), { 1.0f, 0.3f, 0.3f, 0.5f, 0.5f, 0.0f, 0.0f, 0.35f, 0.0f } },
            { QStringLiteral("love"), { 0.8f, 0.8f, 0.8f, 0.2f, 0.2f, 0.0f, 0.0f, 0.0f, 1.0f } },
            { QStringLiteral("sad"), { -0.8f, 0.0f, 0.0f, -0.4f, -0.4f, -0.6f, -0.6f, 0.0f, 0.0f } },
            { QStringLiteral("angry"), { -0.7f, 0.0f, 0.0f, -0.5f, -0.5f, -1.0f, -1.0f, 0.0f, 0.0f } },
            { QStringLiteral("surprised"), { 0.0f, 0.0f, 0.0f, 0.8f, 0.8f, 0.3f, 0.3f, 0.6f, 0.0f } },
            { QStringLiteral("gloomy"), { -0.6f, 0.0f, 0.0f, -0.6f, -0.6f, -0.3f, -0.3f, 0.0f, 0.0f } },
            { QStringLiteral("shy"), { 0.4f, 0.4f, 0.4f, -0.2f, -0.2f, 0.0f, 0.0f, 0.0f, 1.0f } },
            { QStringLiteral("thinking"), { -0.2f, 0.0f, 0.0f, 0.3f, -0.1f, 0.2f, 0.0f, 0.0f, 0.0f } },
        };
        const auto it = moods.find(mood);
        m_target = it != moods.end() ? it->second : std::vector<float>(m_ids.size(), 0.0f);
    }

    void OnLateUpdate(CubismModel *model, csmFloat32 dt) override
    {
        const float k = 1.0f - std::exp(-dt / 0.12f);
        for (size_t i = 0; i < m_ids.size(); i++) {
            m_now[i] += (m_target[i] - m_now[i]) * k;
            if (std::abs(m_now[i]) > 0.001f)
                model->AddParameterValue(m_ids[i], m_now[i]);
        }
    }

private:
    static constexpr const char *kParams[] = {
        "ParamMouthForm", "ParamEyeLSmile", "ParamEyeRSmile", "ParamBrowLY", "ParamBrowRY", "ParamBrowLForm", "ParamBrowRForm", "ParamMouthOpenY", "ParamCheek",
    };
    std::vector<CubismIdHandle> m_ids;
    std::vector<float> m_now, m_target;
};

class Model : public CubismUserModel
{
public:
    struct Expression {
        QString name;
        QString file;
        ACubismMotion *motion = nullptr;
    };

    ~Model() override
    {
        if (!m_textures.empty())
            glDeleteTextures(static_cast<GLsizei>(m_textures.size()), m_textures.data());
        _expressionManager->StopAllMotions();
        for (Expression &e : m_expressions)
            ACubismMotion::Delete(e.motion);
        if (m_empty)
            ACubismMotion::Delete(m_empty);
    }

    const std::vector<Expression> &expressions() const { return m_expressions; }

    void setExpression(const QString &file)
    {
        ACubismMotion *motion = m_empty;
        for (const Expression &e : m_expressions)
            if (e.file == file)
                motion = e.motion;
        if (motion)
            _expressionManager->StartMotion(motion, false);
    }

    void gesture(const QString &name) { m_gesture->start(name); }
    void mood(const QString &name) { m_mood->set(name); }
    float lift() const { return m_gesture ? m_gesture->lift() : 0.0f; }

    bool prepare(const QString &path, QString *error)
    {
        csmSizeInt size = 0;
        std::unique_ptr<csmByte[]> json(readAll(path, &size));
        if (!json) {
            *error = QStringLiteral("cannot read ") + path;
            return false;
        }
        CubismModelSettingJson setting(json.get(), size);
        const QString dir = QFileInfo(path).absolutePath() + QLatin1Char('/');
        auto file = [&](const csmChar *name) { return dir + QString::fromUtf8(name); };

        std::unique_ptr<csmByte[]> moc(readAll(file(setting.GetModelFileName()), &size));
        if (!moc) {
            *error = QStringLiteral("cannot read moc3");
            return false;
        }
        LoadModel(moc.get(), size, true);
        if (!_model) {
            *error = QStringLiteral("moc3 rejected by Cubism Core");
            return false;
        }

        if (std::strlen(setting.GetPhysicsFileName()) > 0) {
            std::unique_ptr<csmByte[]> physics(readAll(file(setting.GetPhysicsFileName()), &size));
            if (physics)
                LoadPhysics(physics.get(), size);
            if (_physics)
                _updateScheduler.AddUpdatableList(CSM_NEW CubismPhysicsUpdater(*_physics));
        }

        if (setting.GetEyeBlinkParameterCount() > 0) {
            _eyeBlink = CubismEyeBlink::Create(&setting);
            _updateScheduler.AddUpdatableList(CSM_NEW CubismEyeBlinkUpdater(m_motionUpdated, *_eyeBlink));
        }

        CubismIdManager *ids = CubismFramework::GetIdManager();
        const CubismIdHandle angleX = ids->GetId(DefaultParameterId::ParamAngleX);
        const CubismIdHandle angleY = ids->GetId(DefaultParameterId::ParamAngleY);
        const CubismIdHandle angleZ = ids->GetId(DefaultParameterId::ParamAngleZ);
        const CubismIdHandle bodyX = ids->GetId(DefaultParameterId::ParamBodyAngleX);

        _breath = CubismBreath::Create();
        csmVector<CubismBreath::BreathParameterData> breath;
        breath.PushBack(CubismBreath::BreathParameterData(angleX, 0.0f, 15.0f, 6.5345f, 0.5f));
        breath.PushBack(CubismBreath::BreathParameterData(angleY, 0.0f, 8.0f, 3.5345f, 0.5f));
        breath.PushBack(CubismBreath::BreathParameterData(angleZ, 0.0f, 10.0f, 5.5345f, 0.5f));
        breath.PushBack(CubismBreath::BreathParameterData(bodyX, 0.0f, 4.0f, 15.5345f, 0.5f));
        breath.PushBack(CubismBreath::BreathParameterData(ids->GetId(DefaultParameterId::ParamBreath), 0.5f, 0.5f, 3.2345f, 0.5f));
        _breath->SetParameters(breath);
        _updateScheduler.AddUpdatableList(CSM_NEW CubismBreathUpdater(*_breath));

        loadExpressions(setting, dir);
        _updateScheduler.AddUpdatableList(CSM_NEW CubismExpressionUpdater(*_expressionManager));
        m_mood = CSM_NEW Mood();
        _updateScheduler.AddUpdatableList(m_mood);
        m_gesture = CSM_NEW Gesture();
        _updateScheduler.AddUpdatableList(m_gesture);

        _look = CubismLook::Create();
        csmVector<CubismLook::LookParameterData> look;
        look.PushBack(CubismLook::LookParameterData(angleX, 30.0f));
        look.PushBack(CubismLook::LookParameterData(angleY, 0.0f, 30.0f));
        look.PushBack(CubismLook::LookParameterData(angleZ, 0.0f, 0.0f, -30.0f));
        look.PushBack(CubismLook::LookParameterData(bodyX, 10.0f));
        look.PushBack(CubismLook::LookParameterData(ids->GetId(DefaultParameterId::ParamEyeBallX), 1.0f));
        look.PushBack(CubismLook::LookParameterData(ids->GetId(DefaultParameterId::ParamEyeBallY), 0.0f, 1.0f));
        _look->SetParameters(look);
        _updateScheduler.AddUpdatableList(CSM_NEW CubismLookUpdater(*_look, *_dragManager));
        _updateScheduler.SortUpdatableList();

        csmMap<csmString, csmFloat32> layout;
        setting.GetLayoutMap(layout);
        _modelMatrix->SetupFromLayout(layout);
        _model->SaveParameters();

        for (csmInt32 i = 0; i < setting.GetTextureCount(); i++) {
            QImage image(file(setting.GetTextureFileName(i)));
            if (image.isNull()) {
                *error = QStringLiteral("cannot read texture ") + QString::fromUtf8(setting.GetTextureFileName(i));
                return false;
            }
            m_images.push_back(image.convertToFormat(QImage::Format_RGBA8888_Premultiplied));
        }
        return true;
    }

    void upload(int width, int height)
    {
        CreateRenderer(width, height);
        auto *renderer = GetRenderer<Rendering::CubismRenderer_OpenGLES2>();
        for (size_t i = 0; i < m_images.size(); i++) {
            const QImage &image = m_images[i];
            GLuint id = 0;
            glGenTextures(1, &id);
            glBindTexture(GL_TEXTURE_2D, id);
            glTexImage2D(GL_TEXTURE_2D, 0, GL_RGBA, image.width(), image.height(), 0, GL_RGBA, GL_UNSIGNED_BYTE, image.constBits());
            glGenerateMipmap(GL_TEXTURE_2D);
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_LINEAR_MIPMAP_LINEAR);
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_LINEAR);
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_S, GL_CLAMP_TO_EDGE);
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_T, GL_CLAMP_TO_EDGE);
            glBindTexture(GL_TEXTURE_2D, 0);
            m_textures.push_back(id);
            renderer->BindTexture(static_cast<csmUint32>(i), id);
            m_textureInfo += QStringLiteral(" %1x%2").arg(image.width()).arg(image.height());
        }
        m_images.clear();
        renderer->IsPremultipliedAlpha(true);
    }

    void step(float dt)
    {
        _model->LoadParameters();
        _model->SaveParameters();
        _updateScheduler.OnLateUpdate(_model, dt);
        _model->Update();
    }

    void draw(CubismMatrix44 &projection)
    {
        projection.MultiplyByMatrix(_modelMatrix);
        auto *renderer = GetRenderer<Rendering::CubismRenderer_OpenGLES2>();
        renderer->SetMvpMatrix(&projection);
        renderer->DrawModel();
    }

    void loadExpressions(CubismModelSettingJson &setting, const QString &dir)
    {
        std::map<QString, QString> names;
        for (const QString &vtube : QDir(dir).entryList({ QStringLiteral("*.vtube.json") }, QDir::Files)) {
            QFile f(dir + vtube);
            if (!f.open(QIODevice::ReadOnly))
                continue;
            for (const QJsonValue &v : QJsonDocument::fromJson(f.readAll()).object().value(QStringLiteral("Hotkeys")).toArray()) {
                const QJsonObject key = v.toObject();
                const QString file = key.value(QStringLiteral("File")).toString();
                if (key.value(QStringLiteral("Action")).toString() == QStringLiteral("ToggleExpression") && !file.isEmpty())
                    names[file] = key.value(QStringLiteral("Name")).toString();
            }
        }
        QStringList files;
        for (csmInt32 i = 0; i < setting.GetExpressionCount(); i++) {
            const QString file = QString::fromUtf8(setting.GetExpressionFileName(i));
            files << file;
            if (!names.count(file))
                names[file] = QString::fromUtf8(setting.GetExpressionName(i));
        }
        for (const QString &file : QDir(dir).entryList({ QStringLiteral("*.exp3.json") }, QDir::Files, QDir::Name))
            if (!files.contains(file))
                files << file;
        for (const QString &file : files) {
            csmSizeInt size = 0;
            std::unique_ptr<csmByte[]> json(readAll(dir + file, &size));
            ACubismMotion *motion = json ? LoadExpression(json.get(), size, file.toUtf8().constData()) : nullptr;
            if (!motion)
                continue;
            const auto name = names.find(file);
            m_expressions.push_back({ name != names.end() && !name->second.isEmpty() ? name->second : QFileInfo(file).baseName(), file, motion });
        }
        m_empty = CubismExpressionMotion::Create(reinterpret_cast<const csmByte *>(kEmptyExpression), sizeof(kEmptyExpression) - 1);
    }

    int drawables() const { return _model->GetDrawableCount(); }
    int parameters() const { return _model->GetParameterCount(); }
    QString textureInfo() const { return m_textureInfo; }

private:
    std::vector<GLuint> m_textures;
    std::vector<QImage> m_images;
    csmBool m_motionUpdated = false;
    QString m_textureInfo;
    std::vector<Expression> m_expressions;
    ACubismMotion *m_empty = nullptr;
    Gesture *m_gesture = nullptr;
    Mood *m_mood = nullptr;
};

class ModelRenderer : public QQuickFramebufferObject::Renderer
{
public:
    QOpenGLFramebufferObject *createFramebufferObject(const QSize &size) override
    {
        m_size = size;
        if (m_model)
            m_model->SetRenderTargetSize(size.width(), size.height());
        return new QOpenGLFramebufferObject(size);
    }

    void synchronize(QQuickFramebufferObject *item) override
    {
        auto *view = static_cast<Live2DView *>(item);
        m_view = view;
        m_wanted = view->source();
        m_look = view->look();
        m_zoom = view->zoom();
        m_offsetY = view->offsetY();
        m_wantedExpression = view->expression();
        m_wantedMood = view->mood();
        if (view->gestureSeq() != m_gestureSeq) {
            m_gestureSeq = view->gestureSeq();
            m_gestureName = view->pendingGesture();
        }
    }

    void render() override
    {
        startFramework();
        if (m_pending.valid()) {
            if (m_pending.wait_for(std::chrono::seconds(0)) == std::future_status::ready)
                finishLoad();
        } else if (m_wanted != m_loaded) {
            startLoad();
        }

        glViewport(0, 0, m_size.width(), m_size.height());
        glClearColor(0, 0, 0, 0);
        glClear(GL_COLOR_BUFFER_BIT);

        if (m_model) {
            const float dt = m_clock.isValid() ? m_clock.nsecsElapsed() / 1e9f : 0.0f;
            m_clock.restart();
            m_model->SetDragging(m_look.x(), m_look.y());
            if (m_wantedExpression != m_shownExpression) {
                m_shownExpression = m_wantedExpression;
                m_model->setExpression(m_shownExpression);
            }
            if (m_wantedMood != m_shownMood) {
                m_shownMood = m_wantedMood;
                m_model->mood(m_shownMood);
            }
            if (!m_gestureName.isEmpty()) {
                m_model->gesture(m_gestureName);
                m_gestureName.clear();
            }

            QElapsedTimer t;
            t.start();
            m_model->step(dt > 0.1f ? 0.1f : dt);
            const qint64 updateNs = t.nsecsElapsed();

            CubismMatrix44 projection;
            const float w = m_size.width(), h = m_size.height();
            if (w < h)
                projection.Scale(m_zoom, m_zoom * w / h);
            else
                projection.Scale(m_zoom * h / w, m_zoom);
            projection.Translate(0.0f, m_offsetY + m_model->lift());
            t.restart();
            m_model->draw(projection);
            const qint64 drawNs = t.nsecsElapsed();

            m_frames++;
            m_updateNs += updateNs;
            m_drawNs += drawNs;
            if (!m_window.isValid())
                m_window.start();
            if (m_window.elapsed() >= 1000) {
                const double secs = m_window.nsecsElapsed() / 1e9;
                const double fps = m_frames / secs;
                const QString stats = QStringLiteral("%1 fps  update %2 ms  draw %3 ms  rss %4 MB")
                                          .arg(fps, 0, 'f', 1)
                                          .arg(m_updateNs / 1e6 / m_frames, 0, 'f', 2)
                                          .arg(m_drawNs / 1e6 / m_frames, 0, 'f', 2)
                                          .arg(rssKb() / 1024);
                std::fprintf(stderr, "[live2d] %s\n", qPrintable(stats));
                if (m_view)
                    QMetaObject::invokeMethod(m_view.data(), "report", Qt::QueuedConnection, Q_ARG(qreal, fps), Q_ARG(QString, stats));
                m_frames = 0;
                m_updateNs = m_drawNs = 0;
                m_window.restart();
            }
        }

        QQuickOpenGLUtils::resetOpenGLState();
    }

private:
    struct Loaded {
        std::unique_ptr<Model> model;
        QString error;
    };

    void startLoad()
    {
        m_loaded = m_wanted;
        m_model.reset();
        if (m_loaded.isEmpty()) {
            status(QString(), QString());
            return;
        }
        status(QStringLiteral("loading"), QString());
        m_loadClock.start();
        m_pending = std::async(std::launch::async, [path = m_loaded] {
            Loaded out;
            auto model = std::make_unique<Model>();
            if (model->prepare(path, &out.error))
                out.model = std::move(model);
            return out;
        });
    }

    void finishLoad()
    {
        Loaded done = m_pending.get();
        if (m_wanted != m_loaded)
            return;
        if (!done.model) {
            std::fprintf(stderr, "[live2d] load failed: %s\n", qPrintable(done.error));
            status(QStringLiteral("error"), done.error);
            return;
        }
        done.model->upload(m_size.width(), m_size.height());
        m_model = std::move(done.model);
        std::fprintf(stderr, "[live2d] loaded %s in %lld ms: %d drawables, %d parameters, textures%s\n",
                     qPrintable(m_loaded), m_loadClock.elapsed(), m_model->drawables(), m_model->parameters(),
                     qPrintable(m_model->textureInfo()));
        m_clock.invalidate();
        m_shownExpression.clear();
        m_shownMood.clear();
        if (!m_wantedExpression.isEmpty()) {
            m_shownExpression = m_wantedExpression;
            m_model->setExpression(m_shownExpression);
        }
        QVariantList list;
        for (const Model::Expression &e : m_model->expressions())
            list << QVariantMap { { QStringLiteral("name"), e.name }, { QStringLiteral("file"), e.file } };
        if (m_view)
            QMetaObject::invokeMethod(m_view.data(), "reportExpressions", Qt::QueuedConnection, Q_ARG(QVariantList, list));
        status(QStringLiteral("ready"), QString());
    }

    void status(const QString &status, const QString &error)
    {
        if (m_view)
            QMetaObject::invokeMethod(m_view.data(), "reportStatus", Qt::QueuedConnection, Q_ARG(QString, status), Q_ARG(QString, error));
    }

    QPointer<Live2DView> m_view;
    QSize m_size;
    QString m_wanted, m_loaded;
    QPointF m_look;
    qreal m_zoom = 1.0, m_offsetY = 0.0;
    QString m_wantedExpression, m_shownExpression, m_wantedMood, m_shownMood, m_gestureName;
    int m_gestureSeq = 0;
    std::unique_ptr<Model> m_model;
    std::future<Loaded> m_pending;
    QElapsedTimer m_clock, m_window, m_loadClock;
    int m_frames = 0;
    qint64 m_updateNs = 0, m_drawNs = 0;
};

}

Live2DView::Live2DView(QQuickItem *parent)
    : QQuickFramebufferObject(parent)
{
    setMirrorVertically(true);
    m_tick.setTimerType(Qt::PreciseTimer);
    connect(&m_tick, &QTimer::timeout, this, [this] { update(); });
}

void Live2DView::retime()
{
    m_tick.setInterval(m_maxFps > 0 ? qRound(1000.0 / m_maxFps) : 0);
    if (m_source.isEmpty())
        m_tick.stop();
    else if (!m_tick.isActive())
        m_tick.start();
}

void Live2DView::setMaxFps(qreal maxFps)
{
    if (qFuzzyCompare(maxFps, m_maxFps))
        return;
    m_maxFps = maxFps;
    emit maxFpsChanged();
    retime();
}

QQuickFramebufferObject::Renderer *Live2DView::createRenderer() const { return new ModelRenderer; }

void Live2DView::setSource(const QString &source)
{
    if (source == m_source)
        return;
    m_source = source;
    emit sourceChanged();
    retime();
    update();
}

void Live2DView::setLook(const QPointF &look)
{
    if (look == m_look)
        return;
    m_look = look;
    emit lookChanged();
    update();
}

void Live2DView::setZoom(qreal zoom)
{
    if (qFuzzyCompare(zoom, m_zoom))
        return;
    m_zoom = zoom;
    emit zoomChanged();
    update();
}

void Live2DView::setOffsetY(qreal offsetY)
{
    if (qFuzzyCompare(offsetY, m_offsetY))
        return;
    m_offsetY = offsetY;
    emit offsetYChanged();
    update();
}

void Live2DView::setExpression(const QString &expression)
{
    if (expression == m_expression)
        return;
    m_expression = expression;
    emit expressionChanged();
    update();
}

void Live2DView::setMood(const QString &mood)
{
    if (mood == m_mood)
        return;
    m_mood = mood;
    emit moodChanged();
    update();
}

void Live2DView::gesture(const QString &name)
{
    m_gesture = name;
    m_gestureSeq++;
    update();
}

void Live2DView::reportExpressions(const QVariantList &expressions)
{
    m_expressions = expressions;
    emit expressionsChanged();
}

void Live2DView::report(qreal fps, const QString &stats)
{
    m_fps = fps;
    m_stats = stats;
    emit statsChanged();
}

void Live2DView::reportStatus(const QString &status, const QString &error)
{
    if (status == m_status && error == m_error)
        return;
    m_status = status;
    m_error = error;
    emit statusChanged();
}

void Live2DView::setShaderDir(const QString &dir) { g_shaderDir = dir; }
