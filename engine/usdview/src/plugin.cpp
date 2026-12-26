// Makes the renderer known to Hydra. `resources/plugInfo.json` says the same to those who have not
// loaded this yet.

#include <pxr/imaging/hd/renderDelegateInfo.h>
#include <pxr/imaging/hd/rendererPlugin.h>
#include <pxr/imaging/hd/rendererPluginRegistry.h>
#include <pxr/imaging/hd/retainedDataSource.h>
#include <pxr/imaging/hd/sceneIndexCreateArgsSchema.h>

#include "n3-usdview/src/delegate.h"

using namespace pxr;

class N3RendererPlugin final : public HdRendererPlugin {
  public:
    bool IsSupported(const HdRendererCreateArgsSchema &, std::string *) const override { return true; }

    HdContainerDataSourceHandle GetSceneIndexCreateArgs() const override {
        const n3::usdview::Delegate delegate({});
        const auto no = HdRetainedTypedSampledDataSource<bool>::New(false);
        HdRenderDelegateInfo info;
        info.materialBindingPurpose = delegate.GetMaterialBindingPurpose();
        info.materialRenderContexts = delegate.GetMaterialRenderContexts();
        info.isPrimvarFilteringNeeded = false;
        info.isCoordSysSupported = false;
        return HdSceneIndexCreateArgsSchema::Builder()
            .SetMotionBlurSupport(no)
            .SetCameraMotionBlurSupport(no)
            .SetLegacyRenderDelegateInfo(HdRetainedTypedSampledDataSource<HdRenderDelegateInfo>::New(info))
            .Build();
    }

    HdRenderDelegate *CreateRenderDelegate() override { return CreateRenderDelegate({}); }

    HdRenderDelegate *CreateRenderDelegate(const HdRenderSettingsMap &settings) override {
        return new n3::usdview::Delegate(settings);
    }

    void DeleteRenderDelegate(HdRenderDelegate *delegate) override { delete delegate; }
};

PXR_NAMESPACE_OPEN_SCOPE

TF_REGISTRY_FUNCTION(TfType) { HdRendererPluginRegistry::Define<N3RendererPlugin>(); }

PXR_NAMESPACE_CLOSE_SCOPE
