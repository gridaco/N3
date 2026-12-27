#include "n3-hydra/src/mended.h"

#include <algorithm>
#include <functional>
#include <limits>
#include <utility>
#include <vector>

#include <pxr/imaging/hd/geomSubsetSchema.h>
#include <pxr/imaging/hd/lazyContainerDataSource.h>
#include <pxr/imaging/hd/materialNetworkSchema.h>
#include <pxr/imaging/hd/materialNodeParameterSchema.h>
#include <pxr/imaging/hd/materialNodeSchema.h>
#include <pxr/imaging/hd/materialSchema.h>
#include <pxr/imaging/hd/overlayContainerDataSource.h>
#include <pxr/imaging/hd/primvarSchema.h>
#include <pxr/imaging/hd/primvarsSchema.h>
#include <pxr/imaging/hd/retainedDataSource.h>
#include <pxr/imaging/hd/sceneIndexPrimView.h>
#include <pxr/imaging/hd/systemMessages.h>
#include <pxr/imaging/hd/tokens.h>
#include <pxr/usd/usd/primRange.h>
#include <pxr/usd/usd/tokens.h>
#include <pxr/usd/usdGeom/pointBased.h>
#include <pxr/usd/usdGeom/subset.h>
#include <pxr/usd/usdShade/nodeGraph.h>
#include <pxr/usd/usdShade/shader.h>
#include <pxr/usd/usdSkel/tokens.h>
#include <pxr/usdImaging/usdSkelImaging/animationSchema.h>
#include <pxr/usdImaging/usdSkelImaging/bindingSchema.h>
#include <pxr/usdImaging/usdSkelImaging/blendShapeSchema.h>
#include <pxr/usdImaging/usdSkelImaging/tokens.h>

#include "n3-hydra/src/around.h"
#include "n3-hydra/src/ask.h"

using namespace pxr;

namespace n3::hydra {
namespace {

// A list for so many points takes no time and no room.
constexpr int FEW_POINTS = 1 << 16;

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
        if (mended_ && name == HdGeomSubsetSchema::GetSchemaToken()) {
            mended_->looks_at_part(path_);
        }
        const HdContainerDataSourceHandle now = look();
        return now ? now->Get(name) : nullptr;
    }

  private:
    Part(const HdSceneIndexBasePtr &scene, const TfWeakPtr<const Mended> &mended, const SdfPath &path)
        : scene_(scene), mended_(mended), path_(path) {}

    HdContainerDataSourceHandle look() const { return scene_ ? scene_->GetPrim(path_).dataSource : nullptr; }

    HdSceneIndexBasePtr scene_;
    TfWeakPtr<const Mended> mended_;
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

// A container of which something is changed when somebody asks for it.
class Corrected : public HdContainerDataSource {
  public:
    HD_DECLARE_DATASOURCE(Corrected);

    using Correct = std::function<HdDataSourceBaseHandle(const TfToken &name, const HdDataSourceBaseHandle &found)>;

    TfTokenVector GetNames() override { return container_->GetNames(); }

    HdDataSourceBaseHandle Get(const TfToken &name) override { return correct_(name, container_->Get(name)); }

  private:
    Corrected(const HdContainerDataSourceHandle &container, const Correct &correct)
        : container_(container), correct_(correct) {}

    HdContainerDataSourceHandle container_;
    Correct correct_;
};

// A list that is made when somebody asks for it. It has other values when the one that it comes from does.
template <class List> class Made : public HdTypedSampledDataSource<List> {
  public:
    HD_DECLARE_DATASOURCE(Made<List>);

    using Time = HdSampledDataSource::Time;
    using LookUp = std::function<HdSampledDataSourceHandle()>;
    using Make = std::function<List(Time)>;

    VtValue GetValue(const Time time) override { return VtValue(GetTypedValue(time)); }

    List GetTypedValue(const Time time) override { return make_(time); }

    bool GetContributingSampleTimesForInterval(const Time start, const Time end, std::vector<Time> *times) override {
        const auto now = comes_from_();
        return now && now->GetContributingSampleTimesForInterval(start, end, times);
    }

  private:
    Made(const LookUp &comes_from, const Make &make) : comes_from_(comes_from), make_(make) {}

    LookUp comes_from_;
    Make make_;
};

HdContainerDataSourceHandle With(const TfToken &name, const HdDataSourceBaseHandle &ours,
                                 const HdContainerDataSourceHandle &container) {
    return HdOverlayContainerDataSource::New(HdRetainedContainerDataSource::New(name, ours), container);
}

// A material together with the color spaces of its textures.
HdContainerDataSourceHandle WithColorSpaces(const HdContainerDataSourceHandle &prim, const UsdStageWeakPtr &stage,
                                            const SdfPath &path) {
    return Corrected::New(prim, [=](const TfToken &name, const HdDataSourceBaseHandle &found) {
        const auto material = HdContainerDataSource::Cast(found);
        if (name != HdMaterialSchema::GetSchemaToken() || !material) {
            return found;
        }
        const auto spaces = HdLazyContainerDataSource::New(
            [=] { return ColorSpacesOf(HdMaterialSchema(material), stage, path); });
        return HdDataSourceBaseHandle(HdOverlayContainerDataSource::New(spaces, material));
    });
}

// The values of a primvar one after the other, as its indices have them. Hydra can do this too, but does not know
// that several values can belong to one index. As in USD, there are none when one of the indices means nothing.
template <class List> List SpreadOut(const HdPrimvarSchema &primvar, const float time) {
    const auto source = primvar.IsIndexed() ? primvar.GetIndexedPrimvarValue() : primvar.GetPrimvarValue();
    const VtValue found = source ? VtValue::Cast<List>(source->GetValue(time)) : VtValue();
    const List values = found.IsEmpty() ? List() : found.UncheckedGet<List>();
    const auto indices = ValueOr(primvar.GetIndices(), VtIntArray(), time);
    if (indices.empty()) {
        return values;
    }
    const size_t in_each = std::max(ValueOr(primvar.GetElementSize(), 1), 1);
    if (HasWrongIndex(indices, values.size() / in_each)) {
        return List();
    }
    List all(indices.size() * in_each);
    auto place = all.begin();
    for (const int index : indices) {
        place = std::copy_n(values.cbegin() + index * in_each, in_each, place);
    }
    return all;
}

template <class List> HdDataSourceBaseHandle WithSpreadOut(const HdPrimvarSchema &primvar) {
    const auto values = Made<List>::New([=] { return primvar.GetPrimvarValue(); },
                                        [=](const float time) { return SpreadOut<List>(primvar, time); });
    return With(HdPrimvarSchemaTokens->primvarValue, values, primvar.GetContainer());
}

// The same with normals that the code for bones can read.
HdDataSourceBaseHandle WithReadableNormals(const HdPrimvarSchema &normals) {
    if (!normals.IsIndexed()) {
        const auto values = normals.GetPrimvarValue();
        const bool is_other = HdTypedSampledDataSource<VtVec3hArray>::Cast(values) ||
                              HdTypedSampledDataSource<VtVec3dArray>::Cast(values);
        return is_other ? WithSpreadOut<VtVec3fArray>(normals) : normals.GetContainer();
    }
    const auto indices = ValueOr(normals.GetIndices(), VtIntArray());
    if (!HasWrongIndex(indices, normals.GetIndexedPrimvarValue()->GetValue(0.0f).GetArraySize())) {
        return WithSpreadOut<VtVec3fArray>(normals);
    }
    // OpenUSD hides the normals of a figure when it cannot turn them, and then nobody hears of it. It turns these,
    // and whoever reads the mesh says that they are not numbers.
    const VtVec3fArray no_numbers(indices.size(), GfVec3f(std::numeric_limits<float>::quiet_NaN()));
    return With(HdPrimvarSchemaTokens->primvarValue, HdRetainedTypedSampledDataSource<VtVec3fArray>::New(no_numbers),
                normals.GetContainer());
}

// A mesh with lists that the code for bones can read.
HdContainerDataSourceHandle WithReadableLists(const HdContainerDataSourceHandle &mesh) {
    const auto correct = [](const TfToken &name, const HdDataSourceBaseHandle &found) {
        const HdPrimvarSchema primvar(HdContainerDataSource::Cast(found));
        if (name == HdPrimvarsSchemaTokens->normals && primvar) {
            return WithReadableNormals(primvar);
        }
        if (name == UsdSkelImagingBindingSchemaTokens->jointIndicesPrimvar && primvar.IsIndexed()) {
            return WithSpreadOut<VtIntArray>(primvar);
        }
        if (name == UsdSkelImagingBindingSchemaTokens->jointWeightsPrimvar && primvar.IsIndexed()) {
            return WithSpreadOut<VtFloatArray>(primvar);
        }
        return found;
    };
    return Corrected::New(mesh, [=](const TfToken &name, const HdDataSourceBaseHandle &found) {
        const auto primvars = HdContainerDataSource::Cast(found);
        return name == HdPrimvarsSchema::GetSchemaToken() && primvars
                   ? HdDataSourceBaseHandle(Corrected::New(primvars, correct))
                   : found;
    });
}

// An animation that has at least as many names of blend shapes as weights for them. Those that the file does
// not have are empty.
HdContainerDataSourceHandle WithNames(const HdContainerDataSourceHandle &prim) {
    const auto animation = UsdSkelImagingAnimationSchema::GetFromParent(prim);
    const auto fill_up = [=](const float time) {
        auto names = ValueOr(animation.GetBlendShapes(), VtTokenArray(), time);
        const auto weights = ValueOr(animation.GetBlendShapeWeights(), VtFloatArray(), time);
        names.resize(std::max(names.size(), weights.size()));
        return names;
    };
    const auto names = Made<VtTokenArray>::New([=] { return animation.GetBlendShapes(); }, fill_up);
    return With(UsdSkelImagingAnimationSchema::GetSchemaToken(),
                UsdSkelImagingAnimationSchema::Builder().SetBlendShapes(names).Build(), prim);
}

// A blend shape that moves no point with a number that no mesh has.
HdContainerDataSourceHandle WithoutFarPoints(const HdContainerDataSourceHandle &prim,
                                             const TfWeakPtr<const Mended> &mended) {
    const auto shape = UsdSkelImagingBlendShapeSchema::GetFromParent(prim);
    const auto leave_out = [=](const float time) {
        auto points = ValueOr(shape.GetPointIndices(), VtIntArray(), time);
        const auto largest = std::max_element(points.cbegin(), points.cend());
        if (largest != points.cend() && *largest >= FEW_POINTS && mended) {
            const size_t most = mended->most_points();
            const auto is_far = [=](int point) { return point >= 0 && size_t(point) >= most; };
            std::replace_if(points.begin(), points.end(), is_far, -1); // OpenUSD skips these
        }
        return points;
    };
    const auto near = Made<VtIntArray>::New([=] { return shape.GetPointIndices(); }, leave_out);
    return With(UsdSkelImagingBlendShapeSchema::GetSchemaToken(),
                UsdSkelImagingBlendShapeSchema::Builder().SetPointIndices(near).Build(), prim);
}

} // namespace

Mended::Mended(const HdSceneIndexBaseRefPtr &scene, const UsdStageRefPtr &stage)
    : HdSingleInputFilteringSceneIndexBase(scene), stage_(stage) {
    key_ = TfNotice::Register(TfCreateWeakPtr(this), &Mended::note, UsdStagePtr(stage));
}

Mended::~Mended() { TfNotice::Revoke(key_); }

void Mended::note(const UsdNotice::ObjectsChanged &notice) {
    const auto look = [&](const UsdNotice::ObjectsChanged::PathRange &paths, std::set<SdfPath> &things) {
        for (const SdfPath &path : paths) {
            things.insert(path.GetPrimPath());
            if (path.GetNameToken() == UsdTokens->colorSpaceName) {
                recolored_.insert(path.GetPrimPath());
            }
            if (path.IsPropertyPath() && (TfStringStartsWith(path.GetName(), "skel:") ||
                                          TfStringStartsWith(path.GetName(), "primvars:skel:"))) {
                rebound_.insert(path.GetPrimPath());
            }
        }
    };
    look(notice.GetResyncedPaths(), come_or_gone_);
    look(notice.GetChangedInfoOnlyPaths(), changed_);
    const std::lock_guard<std::mutex> alone(lock_);
    most_points_.reset();
}

void Mended::say_the_rest() {
    const HdSceneIndexBaseRefPtr &scene = _GetInputSceneIndex();
    Observer::DirtiedPrimEntries entries;
    Observer::AddedPrimEntries bones;
    std::set<SdfPath> materials;
    const auto read_material_again = [&](const UsdPrim &prim) {
        for (const UsdShadeMaterial &material : MaterialsAround(prim)) {
            materials.insert(material.GetPath());
        }
    };
    // Whatever these move is read again when they come again.
    const auto read_bones_again = [&](const SdfPath &path) {
        const TfToken kind = scene->GetPrim(path).primType;
        if (kind == UsdSkelImagingPrimTypeTokens->skeleton || kind == UsdSkelImagingPrimTypeTokens->skelAnimation ||
            kind == UsdSkelImagingPrimTypeTokens->skelBlendShape) {
            bones.push_back({path, kind});
        }
    };
    // Everything below can get its bones from there.
    for (const SdfPath &path : std::exchange(rebound_, {})) {
        for (const SdfPath &below : HdSceneIndexPrimView(scene, path)) {
            if (scene->GetPrim(below).primType == HdPrimTypeTokens->mesh) {
                bones.push_back({below, HdPrimTypeTokens->mesh});
            }
        }
    }
    for (const SdfPath &path : std::exchange(recolored_, {})) {
        if (const UsdPrim prim = stage_->GetPrimAtPath(path)) {
            // Hydra also describes lights as materials.
            static const HdDataSourceLocatorSet colors{HdPrimvarsSchema::GetDefaultLocator(),
                                                       HdMaterialSchema::GetDefaultLocator()};
            for (const SdfPath &below : HdSceneIndexPrimView(scene, path)) {
                entries.push_back({below, colors});
            }
            read_material_again(prim);
        }
    }
    for (const SdfPath &path : std::exchange(come_or_gone_, {})) {
        // What is gone is only missed by what is above it.
        for (const SdfPath &above : path.GetAncestorsRange()) {
            if (const UsdPrim prim = stage_->GetPrimAtPath(above)) {
                read_material_again(prim);
                break;
            }
        }
        read_bones_again(path);
    }
    for (const SdfPath &path : std::exchange(changed_, {})) {
        const UsdPrim prim = stage_->GetPrimAtPath(path);
        const bool is_shader = prim && prim.IsA<UsdShadeShader>();
        const bool is_known = is_shader && prim.GetParent().IsA<UsdShadeMaterial>();
        if (!is_known && (is_shader || (prim && prim.IsA<UsdShadeNodeGraph>()))) {
            read_material_again(prim);
        }
        read_bones_again(path);
    }
    _SendPrimsAdded(bones);
    for (const SdfPath &path : materials) {
        entries.push_back({path, HdMaterialSchema::GetDefaultLocator()});
    }
    if (!entries.empty()) {
        scene->SystemMessage(HdSystemMessageTokens->dropCaches, nullptr);
        _SendPrimsDirtied(entries);
    }
}

size_t Mended::most_points() const {
    const std::lock_guard<std::mutex> alone(lock_);
    if (!most_points_) {
        size_t most = 0;
        const auto look = [&](const UsdPrimRange &prims) {
            for (const UsdPrim &prim : prims) {
                VtVec3fArray points;
                if (prim.HasRelationship(UsdSkelTokens->skelBlendShapeTargets)) {
                    UsdGeomPointBased(prim).GetPointsAttr().Get(&points, UsdTimeCode::EarliestTime());
                }
                most = std::max(most, points.size());
            }
        };
        look(stage_->Traverse());
        for (const UsdPrim &prototype : stage_->GetPrototypes()) {
            look(UsdPrimRange(prototype));
        }
        most_points_ = most;
    }
    return *most_points_;
}

void Mended::looks_at_part(const SdfPath &path) const {
    const UsdGeomSubset part(stage_->GetPrimAtPath(path));
    if (part && part.GetIndicesAttr().ValueMightBeTimeVarying()) {
        const std::lock_guard<std::mutex> alone(lock_);
        animated_parts_.insert(path);
    }
}

void Mended::say_the_rest_of_a_frame() {
    Observer::DirtiedPrimEntries entries;
    // Whoever looks again is noted again.
    for (const SdfPath &path : std::exchange(animated_parts_, {})) {
        entries.push_back({path, HdGeomSubsetSchema::GetDefaultLocator()});
    }
    _SendPrimsDirtied(entries);
}

HdSceneIndexPrim Mended::GetPrim(const SdfPath &path) const {
    HdSceneIndexPrim prim = _GetInputSceneIndex()->GetPrim(path);
    if (prim.primType == HdPrimTypeTokens->geomSubset) {
        prim.dataSource = Part::New(_GetInputSceneIndex(), TfCreateWeakPtr(this), path);
    } else if (!prim.dataSource) {
        return prim;
    } else if (prim.primType == HdPrimTypeTokens->mesh) {
        prim.dataSource = WithReadableLists(prim.dataSource);
    } else if (prim.primType == HdPrimTypeTokens->material) {
        prim.dataSource = WithColorSpaces(prim.dataSource, stage_, path);
    } else if (prim.primType == UsdSkelImagingPrimTypeTokens->skelAnimation) {
        prim.dataSource = WithNames(prim.dataSource);
    } else if (prim.primType == UsdSkelImagingPrimTypeTokens->skelBlendShape) {
        prim.dataSource = WithoutFarPoints(prim.dataSource, TfCreateWeakPtr(this));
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
    _SendPrimsDirtied(entries);
}

} // namespace n3::hydra
