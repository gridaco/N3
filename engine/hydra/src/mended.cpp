#include "n3-hydra/src/mended.h"

#include <utility>
#include <vector>

#include <pxr/imaging/hd/geomSubsetSchema.h>
#include <pxr/imaging/hd/lazyContainerDataSource.h>
#include <pxr/imaging/hd/materialNetworkSchema.h>
#include <pxr/imaging/hd/materialNodeParameterSchema.h>
#include <pxr/imaging/hd/materialNodeSchema.h>
#include <pxr/imaging/hd/materialSchema.h>
#include <pxr/imaging/hd/overlayContainerDataSource.h>
#include <pxr/imaging/hd/retainedDataSource.h>
#include <pxr/imaging/hd/systemMessages.h>
#include <pxr/imaging/hd/tokens.h>
#include <pxr/usd/usdShade/shader.h>
#include <pxr/usd/usdShade/utils.h>

using namespace pxr;

namespace n3::hydra {
namespace {

// Others keep these objects while the file changes, so they look everything up for every question.
// They must not keep the scene or the stage alive. OpenUSD throws them away on another thread, and a
// stage that closes there breaks when somebody still changes one of its files.

// A part of a mesh.
class Part : public HdContainerDataSource {
  public:
    HD_DECLARE_DATASOURCE(Part);

    TfTokenVector GetNames() override {
        const HdContainerDataSourceHandle now = look();
        return now ? now->GetNames() : TfTokenVector();
    }

    HdDataSourceBaseHandle Get(const TfToken &name) override {
        const HdContainerDataSourceHandle now = look();
        return now ? now->Get(name) : nullptr;
    }

  private:
    Part(const HdSceneIndexBasePtr &scene, const SdfPath &path) : scene_(scene), path_(path) {}

    HdContainerDataSourceHandle look() const { return scene_ ? scene_->GetPrim(path_).dataSource : nullptr; }

    HdSceneIndexBasePtr scene_;
    SdfPath path_;
};

// Things with names, which can hold others of their kind.
class Tree {
  public:
    void add(const TfToken &name, const HdDataSourceBaseHandle &what) {
        names_.push_back(name);
        all_.push_back(what);
    }

    bool is_empty() const { return names_.empty(); }

    HdContainerDataSourceHandle container() const {
        return HdRetainedContainerDataSource::New(names_.size(), names_.data(), all_.data());
    }

  private:
    TfTokenVector names_;
    std::vector<HdDataSourceBaseHandle> all_;
};

// The color spaces that the textures of a material name themselves, at their place in Hydra.
HdContainerDataSourceHandle ColorSpacesOf(const HdMaterialSchema &material, const UsdStageWeakPtr &stage,
                                          const SdfPath &path) {
    static const TfToken name_in_file("sourceColorSpace");
    if (!stage) {
        return nullptr;
    }
    Tree networks;
    for (const TfToken &renderers : material.GetRenderContexts()) {
        if (renderers == HdMaterialSchemaTokens->all) {
            continue; // nobody asks for these
        }
        Tree nodes;
        for (const TfToken &node : material.GetMaterialNetwork(renderers).GetNodes().GetNames()) {
            const UsdShadeShader shader(stage->GetPrimAtPath(SdfPath(node).MakeAbsolutePath(path)));
            const UsdShadeInput input = shader ? shader.GetInput(name_in_file) : UsdShadeInput();
            if (!input) {
                continue;
            }
            TfToken space;
            for (const UsdAttribute &source : input.GetValueProducingAttributes()) {
                if (source.Get(&space)) {
                    break;
                }
            }
            if (space.IsEmpty()) {
                continue;
            }
            const auto value = HdRetainedTypedSampledDataSource<TfToken>::New(space);
            const auto parameter = HdMaterialNodeParameterSchema::Builder().SetValue(value).Build();
            nodes.add(node, HdMaterialNodeSchema::Builder()
                                .SetParameters(HdRetainedContainerDataSource::New(name_in_file, parameter))
                                .Build());
        }
        if (!nodes.is_empty()) {
            networks.add(renderers, HdMaterialNetworkSchema::Builder().SetNodes(nodes.container()).Build());
        }
    }
    return networks.container();
}

// A material together with the color spaces of its textures.
class Material : public HdContainerDataSource {
  public:
    HD_DECLARE_DATASOURCE(Material);

    TfTokenVector GetNames() override { return prim_->GetNames(); }

    HdDataSourceBaseHandle Get(const TfToken &name) override {
        const HdDataSourceBaseHandle found = prim_->Get(name);
        const auto material = HdContainerDataSource::Cast(found);
        if (name != HdMaterialSchema::GetSchemaToken() || !material) {
            return found;
        }
        const auto spaces = HdLazyContainerDataSource::New([material, stage = stage_, path = path_] {
            return ColorSpacesOf(HdMaterialSchema(material), stage, path);
        });
        return HdOverlayContainerDataSource::New(spaces, material);
    }

  private:
    Material(const HdContainerDataSourceHandle &prim, const UsdStageWeakPtr &stage, const SdfPath &path)
        : prim_(prim), stage_(stage), path_(path) {}

    HdContainerDataSourceHandle prim_;
    UsdStageWeakPtr stage_;
    SdfPath path_;
};

} // namespace

Mended::Mended(const HdSceneIndexBaseRefPtr &scene, const UsdStageRefPtr &stage)
    : HdSingleInputFilteringSceneIndexBase(scene), stage_(stage) {
    key_ = TfNotice::Register(TfCreateWeakPtr(this), &Mended::note, UsdStagePtr(stage));
}

Mended::~Mended() { TfNotice::Revoke(key_); }

void Mended::note(const UsdNotice::ObjectsChanged &notice) {
    for (const SdfPath &path : notice.GetResyncedPaths()) {
        if (path.IsPropertyPath() && UsdShadeUtils::GetType(path.GetNameToken()) == UsdShadeAttributeType::Output) {
            outputs_.insert(path);
        }
    }
}

void Mended::say_the_rest() {
    Observer::DirtiedPrimEntries entries;
    for (const SdfPath &path : std::exchange(outputs_, {})) {
        const UsdAttribute output = stage_->GetAttributeAtPath(path);
        const SdfPath thing = path.GetPrimPath();
        if (!(output && output.IsAuthored()) &&
            _GetInputSceneIndex()->GetPrim(thing).primType == HdPrimTypeTokens->material) {
            entries.push_back({thing, HdMaterialSchema::GetDefaultLocator()});
        }
    }
    if (!entries.empty()) {
        // OpenUSD keeps the materials that it has shown, and does not know that these are different.
        _GetInputSceneIndex()->SystemMessage(HdSystemMessageTokens->dropCaches, nullptr);
        _SendPrimsDirtied(entries);
    }
}

HdSceneIndexPrim Mended::GetPrim(const SdfPath &path) const {
    HdSceneIndexPrim prim = _GetInputSceneIndex()->GetPrim(path);
    if (prim.primType == HdPrimTypeTokens->geomSubset) {
        prim.dataSource = Part::New(_GetInputSceneIndex(), path);
    } else if (prim.primType == HdPrimTypeTokens->material && prim.dataSource) {
        prim.dataSource = Material::New(prim.dataSource, stage_, path);
    }
    return prim;
}

SdfPathVector Mended::GetChildPrimPaths(const SdfPath &path) const {
    return _GetInputSceneIndex()->GetChildPrimPaths(path);
}

void Mended::_PrimsAdded(const HdSceneIndexBase &, const Observer::AddedPrimEntries &entries) {
    _SendPrimsAdded(entries);
}

void Mended::_PrimsRemoved(const HdSceneIndexBase &, const Observer::RemovedPrimEntries &entries) {
    _SendPrimsRemoved(entries);
}

void Mended::_PrimsDirtied(const HdSceneIndexBase &, const Observer::DirtiedPrimEntries &entries) {
    static const HdDataSourceLocatorSet nameless = {HdDataSourceLocator(HdGeomSubsetSchemaTokens->indices),
                                                    HdDataSourceLocator(HdGeomSubsetSchemaTokens->type)};
    Observer::DirtiedPrimEntries named = entries;
    for (Observer::DirtiedPrimEntry &entry : named) {
        if (entry.dirtyLocators.Intersects(nameless)) {
            entry.dirtyLocators.insert(HdGeomSubsetSchema::GetDefaultLocator());
        }
    }
    _SendPrimsDirtied(named);
}

} // namespace n3::hydra
