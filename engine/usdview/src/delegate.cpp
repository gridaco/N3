#include "n3-usdview/src/delegate.h"

#include <string>

#include <pxr/base/tf/envSetting.h>
#include <pxr/imaging/hd/aov.h>
#include <pxr/imaging/hd/camera.h>
#include <pxr/imaging/hd/changeTracker.h>
#include <pxr/imaging/hd/instancer.h>
#include <pxr/imaging/hd/sprim.h>
#include <pxr/imaging/hd/tokens.h>

#include "n3-usdview/src/bridge.rs.h"
#include "n3-usdview/src/buffer.h"
#include "n3-usdview/src/pass.h"

PXR_NAMESPACE_OPEN_SCOPE

// For programs that have no window for settings.
TF_DEFINE_ENV_SETTING(N3_SAMPLES, 1024, "How many samples a finished picture of N3 has for each pixel.");
TF_DEFINE_ENV_SETTING(N3_REMOVE_NOISE, true, "Whether N3 takes the noise out of its pictures.");

PXR_NAMESPACE_CLOSE_SCOPE

using namespace pxr;

namespace n3::usdview {
namespace {

const TfToken REMOVE_NOISE("n3:removeNoise");

// After that many failures in a row, another one is not worth it.
constexpr int MOST_FAILURES = 3;

// Some faces of a mesh, with a material of their own. We read them from the scene. But whenever such a part
// comes, changes or goes, OpenUSD wants to mark its mesh, and complains because it has no meshes of ours. It
// does not if it may keep the part.
class Part final : public HdSprim {
  public:
    using HdSprim::HdSprim;

    void Sync(HdSceneDelegate *, HdRenderParam *, HdDirtyBits *changes) override {
        *changes = HdChangeTracker::Clean;
    }

    HdDirtyBits GetInitialDirtyBitsMask() const override { return HdChangeTracker::Clean; }
};

} // namespace

Delegate::Delegate(const HdRenderSettingsMap &settings) : HdRenderDelegate(settings) {
    _PopulateDefaultSettings(GetRenderSettingDescriptors());
}

Delegate::~Delegate() = default;

bool Delegate::draw(const View &view) {
    const GfVec2i size(view.width, view.height);
    if (size != size_) {
        // What was too much for the card may fit now.
        size_ = size;
        failures_ = 0;
    }
    if (!scene_ || failures_ >= MOST_FAILURES) {
        return false;
    }
    View asked = view;
    asked.samples = std::max(1, GetRenderSetting<int>(HdRenderSettingsTokens->convergedSamplesPerPixel, 1024));
    asked.removes_noise = GetRenderSetting<bool>(REMOVE_NOISE, true);
    try {
        if (!drawing_) {
            auto scene = std::make_unique<hydra::Hydra>(scene_, /* shows_cages */ false);
            drawing_ = std::make_unique<rust::Box<Drawing>>(begin(std::move(scene)));
        }
        const bool is_new = (*drawing_)->draw(asked);
        for (const rust::String &news : (*drawing_)->news()) {
            TF_WARN("N3: %s", std::string(news).c_str());
        }
        failures_ = is_new ? 0 : failures_;
        return is_new;
    } catch (const std::exception &error) {
        // Mostly the graphics card is gone. Then everything has to be made again.
        drawing_.reset();
        ++failures_;
        TF_RUNTIME_ERROR("N3 cannot draw: %s", error.what());
        return false;
    }
}

bool Delegate::is_finished() const {
    return failures_ >= MOST_FAILURES || (drawing_ && (*drawing_)->is_finished());
}

const TfTokenVector &Delegate::GetSupportedRprimTypes() const {
    static const TfTokenVector none;
    return none;
}

const TfTokenVector &Delegate::GetSupportedSprimTypes() const {
    static const TfTokenVector types = {HdPrimTypeTokens->camera, HdPrimTypeTokens->geomSubset};
    return types;
}

const TfTokenVector &Delegate::GetSupportedBprimTypes() const {
    static const TfTokenVector types = {HdPrimTypeTokens->renderBuffer};
    return types;
}

HdAovDescriptor Delegate::GetDefaultAovDescriptor(const TfToken &name) const {
    if (name == HdAovTokens->color) {
        return {HdFormatFloat16Vec4, false, VtValue(GfVec4f(0.0f))};
    }
    if (name == HdAovTokens->depth) {
        return {HdFormatFloat32, false, VtValue(1.0f)};
    }
    return {};
}

HdRenderSettingDescriptorList Delegate::GetRenderSettingDescriptors() const {
    return {
        {"Samples per pixel", HdRenderSettingsTokens->convergedSamplesPerPixel, VtValue(TfGetEnvSetting(N3_SAMPLES))},
        {"Remove noise", REMOVE_NOISE, VtValue(TfGetEnvSetting(N3_REMOVE_NOISE))},
    };
}

VtDictionary Delegate::GetRenderStats() const {
    const int samples = drawing_ ? (*drawing_)->samples() : 0;
    return {{HdPerfTokens->numCompletedSamples.GetString(), VtValue(samples)}};
}

TfToken Delegate::GetMaterialBindingPurpose() const { return HdTokens->full; }

TfTokenVector Delegate::GetMaterialRenderContexts() const {
    // The empty one is for materials that every renderer should know.
    return {TfToken("mtlx"), TfToken()};
}

HdRenderPassSharedPtr Delegate::CreateRenderPass(HdRenderIndex *index, const HdRprimCollection &collection) {
    return std::make_shared<Pass>(index, collection, *this);
}

// We read copies from the scene, but OpenUSD complains when it wants to change one that is not there.
HdInstancer *Delegate::CreateInstancer(HdSceneDelegate *scene, const SdfPath &path) {
    return new HdInstancer(scene, path);
}

void Delegate::DestroyInstancer(HdInstancer *instancer) { delete instancer; }

HdSprim *Delegate::CreateSprim(const TfToken &type, const SdfPath &path) {
    if (type == HdPrimTypeTokens->geomSubset) {
        return new Part(path);
    }
    return type == HdPrimTypeTokens->camera ? new HdCamera(path) : nullptr;
}

HdSprim *Delegate::CreateFallbackSprim(const TfToken &type) { return CreateSprim(type, SdfPath::EmptyPath()); }

void Delegate::DestroySprim(HdSprim *thing) { delete thing; }

HdBprim *Delegate::CreateBprim(const TfToken &type, const SdfPath &path) {
    return type == HdPrimTypeTokens->renderBuffer ? new Buffer(path) : nullptr;
}

HdBprim *Delegate::CreateFallbackBprim(const TfToken &type) { return CreateBprim(type, SdfPath::EmptyPath()); }

void Delegate::DestroyBprim(HdBprim *thing) { delete thing; }

} // namespace n3::usdview
