// What Hydra calls a renderer.
#pragma once

#include <memory>

#include <pxr/imaging/hd/renderDelegate.h>
#include <pxr/imaging/hd/resourceRegistry.h>

#include "rust/cxx.h"

namespace n3::usdview {

// Written by cxx from bridge.rs.
struct Drawing;
struct View;

// The renderer reads the scene by itself, all at once. So Hydra does not have to make anything out of
// it but the cameras and the buffers.
class Delegate final : public pxr::HdRenderDelegate {
  public:
    explicit Delegate(const pxr::HdRenderSettingsMap &settings);
    ~Delegate() override;

    void SetTerminalSceneIndex(const pxr::HdSceneIndexBaseRefPtr &scene) override { scene_ = scene; }

    // Goes on with the picture for a moment. False when there is nothing new.
    bool draw(const View &view);
    // Nothing if that has failed.
    const Drawing *drawing() const { return drawing_ ? &**drawing_ : nullptr; }
    // Whether it is no use to ask again.
    bool is_finished() const;

    const pxr::TfTokenVector &GetSupportedRprimTypes() const override;
    const pxr::TfTokenVector &GetSupportedSprimTypes() const override;
    const pxr::TfTokenVector &GetSupportedBprimTypes() const override;
    pxr::HdResourceRegistrySharedPtr GetResourceRegistry() const override { return resources_; }
    pxr::HdAovDescriptor GetDefaultAovDescriptor(const pxr::TfToken &name) const override;
    pxr::HdRenderSettingDescriptorList GetRenderSettingDescriptors() const override;
    pxr::VtDictionary GetRenderStats() const override;
    pxr::TfToken GetMaterialBindingPurpose() const override;
    pxr::TfTokenVector GetMaterialRenderContexts() const override;

    pxr::HdRenderPassSharedPtr CreateRenderPass(pxr::HdRenderIndex *index,
                                                const pxr::HdRprimCollection &collection) override;
    pxr::HdInstancer *CreateInstancer(pxr::HdSceneDelegate *scene, const pxr::SdfPath &path) override;
    void DestroyInstancer(pxr::HdInstancer *instancer) override;
    pxr::HdRprim *CreateRprim(const pxr::TfToken &, const pxr::SdfPath &) override { return nullptr; }
    void DestroyRprim(pxr::HdRprim *) override {}
    pxr::HdSprim *CreateSprim(const pxr::TfToken &type, const pxr::SdfPath &path) override;
    pxr::HdSprim *CreateFallbackSprim(const pxr::TfToken &type) override;
    void DestroySprim(pxr::HdSprim *thing) override;
    pxr::HdBprim *CreateBprim(const pxr::TfToken &type, const pxr::SdfPath &path) override;
    pxr::HdBprim *CreateFallbackBprim(const pxr::TfToken &type) override;
    void DestroyBprim(pxr::HdBprim *thing) override;
    void CommitResources(pxr::HdChangeTracker *) override {}

  private:
    pxr::HdSceneIndexBaseRefPtr scene_;
    std::unique_ptr<rust::Box<Drawing>> drawing_;
    // How often it had to be made anew without a picture in between, and for a picture of which size.
    int failures_ = 0;
    pxr::GfVec2i size_{0};
    pxr::HdResourceRegistrySharedPtr resources_ = std::make_shared<pxr::HdResourceRegistry>();
};

} // namespace n3::usdview
