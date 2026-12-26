// A host in a few lines, for test_usdview.py. In Python, OpenUSD's engine does not say what is in its
// buffers, and OpenUSD's programs only ever ask for a whole picture.
#include <algorithm>
#include <string>

#include <pxr/base/gf/vec4h.h>
#include <pxr/base/tf/stringUtils.h>
#include <pxr/imaging/cameraUtil/framing.h>
#include <pxr/imaging/hd/renderBuffer.h>
#include <pxr/usd/usd/prim.h>
#include <pxr/usd/usd/stage.h>
#include <pxr/usd/usdUtils/stageCache.h>
#include <pxr/usdImaging/usdImagingGL/engine.h>

using namespace pxr;

struct Host {
    explicit Host(const UsdStageRefPtr &stage) : stage(stage), engine(parameters()) {
        engine.SetEnablePresentation(false);
    }

    static UsdImagingGLEngine::Parameters parameters() {
        UsdImagingGLEngine::Parameters out;
        out.gpuEnabled = false;
        out.rendererPluginId = TfToken("N3RendererPlugin");
        return out;
    }

    UsdStageRefPtr stage;
    UsdImagingGLEngine engine;
    UsdImagingGLRenderParams params;
};

extern "C" {

// `stage` is its number in OpenUSD's cache.
Host *host_open(long stage, const char *camera) {
    auto *const host = new Host(UsdUtilsStageCache::Get().Find(UsdStageCache::Id::FromLongInt(stage)));
    host->engine.SetCameraPath(SdfPath(camera));
    return host;
}

void host_close(Host *host) { delete host; }

// `outputs` are names with commas between them.
void host_wants(Host *host, const char *outputs, int width, int height) {
    TfTokenVector names;
    for (const std::string &name : TfStringSplit(outputs, ",")) {
        names.push_back(TfToken(name));
    }
    host->engine.SetRendererAovs(names);
    host->engine.SetRenderBufferSize(GfVec2i(width, height));
    host->engine.SetFraming(CameraUtilFraming(GfRect2i(GfVec2i(0, 0), width, height)));
}

void host_shows(Host *host, const float *background, bool guides) {
    host->params.clearColor = GfVec4f(background);
    host->params.showGuides = guides;
}

void host_switch(Host *host, const char *setting, bool value) {
    host->engine.SetRendererSetting(TfToken(setting), VtValue(value));
}

void host_number(Host *host, const char *setting, int value) {
    host->engine.SetRendererSetting(TfToken(setting), VtValue(value));
}

// Whether the picture is finished.
bool host_draw(Host *host) {
    host->engine.Render(host->stage->GetPseudoRoot(), host->params);
    return host->engine.IsConverged();
}

// Four numbers for each pixel of a color and one for each of a depth. False if there are not `count`.
bool host_read(Host *host, const char *output, float *out, size_t count) {
    HdRenderBuffer *const buffer = host->engine.GetAovRenderBuffer(TfToken(output));
    if (!buffer) {
        return false;
    }
    const bool is_color = buffer->GetFormat() == HdFormatFloat16Vec4;
    if (count != size_t(buffer->GetWidth()) * buffer->GetHeight() * (is_color ? 4 : 1)) {
        return false;
    }
    const void *const data = buffer->Map();
    if (is_color) {
        std::copy_n(static_cast<const GfHalf *>(data), count, out);
    } else {
        std::copy_n(static_cast<const float *>(data), count, out);
    }
    buffer->Unmap();
    return true;
}

} // extern "C"
