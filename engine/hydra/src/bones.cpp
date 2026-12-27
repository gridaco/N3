#include "n3-hydra/src/bones.h"

#include <algorithm>
#include <set>

#include <pxr/imaging/hd/extComputationSchema.h>
#include <pxr/imaging/hd/instancedBySchema.h>
#include <pxr/imaging/hd/primvarsSchema.h>
#include <pxr/imaging/hd/tokens.h>
#include <pxr/usd/usdSkel/tokens.h>
#include <pxr/usd/usdSkel/topology.h>
#include <pxr/usdImaging/usdSkelImaging/animationSchema.h>
#include <pxr/usdImaging/usdSkelImaging/bindingSchema.h>
#include <pxr/usdImaging/usdSkelImaging/blendShapeSchema.h>
#include <pxr/usdImaging/usdSkelImaging/inbetweenShapeSchema.h>
#include <pxr/usdImaging/usdSkelImaging/skeletonSchema.h>
#include <pxr/usdImaging/usdSkelImaging/tokens.h>

#include "n3-hydra/src/ask.h"

using namespace pxr;

namespace n3::hydra {
namespace {

template <class Source> size_t Count(const Source &source) {
    return source ? source->GetTypedValue(0.0f).size() : 0;
}

bool Has(const VtTokenArray &names, const TfToken &name) {
    return std::find(names.cbegin(), names.cend(), name) != names.cend();
}

// What a message calls something. In a copy, its path is one that only Hydra knows.
std::string Called(const char *what, const TfToken &name) {
    return TfStringPrintf("Its %s `%s`", what, name.GetText());
}

// Which bones hold the points of a mesh, and how much. `is_there` says it for each bone that can be named.
void LookAtSkin(const HdPrimvarsSchema &primvars, size_t points, const std::vector<bool> &is_there, Wrong &wrong) {
    const auto holds = primvars.GetPrimvar(UsdSkelImagingBindingSchemaTokens->jointIndicesPrimvar);
    const auto how_much = primvars.GetPrimvar(UsdSkelImagingBindingSchemaTokens->jointWeightsPrimvar);
    const auto bones = ValueOr(HdIntArrayDataSource::Cast(holds.GetPrimvarValue()), VtIntArray());
    const auto weights = ValueOr(HdFloatArrayDataSource::Cast(how_much.GetPrimvarValue()), VtFloatArray());
    if (bones.empty() && weights.empty()) {
        return;
    }
    // Otherwise the same bones hold all points.
    const bool each_point = ValueOr(holds.GetInterpolation(), TfToken()) != HdPrimvarSchemaTokens->constant;
    const size_t places = each_point ? points : 1;
    const size_t in_each = each_point ? std::max(ValueOr(how_much.GetElementSize(), 1), 0) : bones.size();
    if (bones.size() != weights.size() || bones.size() != places * in_each) {
        wrong.push_back(TfStringPrintf("It has %zu bones and %zu weights for %zu points, which does not fit. "
                                       "It is in the wrong place.",
                                       bones.size(), weights.size(), points));
        return;
    }
    size_t lost = 0;
    size_t loose = 0;
    for (size_t place = 0; place < places; ++place) {
        bool is_lost = false;
        float held = 0;
        for (size_t i = place * in_each; i < (place + 1) * in_each; ++i) {
            const int bone = bones[i];
            // OpenUSD gives up at such a number, even without any weight.
            const bool is_none = bone < 0 || size_t(bone) >= is_there.size();
            is_lost |= is_none || (!is_there[bone] && weights[i] != 0);
            held += weights[i];
        }
        lost += is_lost;
        loose += held == 0;
    }
    if (lost > 0) {
        wrong.push_back(TfStringPrintf("%zu of its %zu points are held by bones that its skeleton does not have. "
                                       "Some of it is in the wrong place.",
                                       lost * points / places, points));
    }
    if (loose > 0) {
        wrong.push_back(TfStringPrintf("%zu of its %zu points are held by no bone. They fall onto one place.",
                                       loose * points / places, points));
    }
}

// Returns whether it also has normals of its own.
bool LookAtShape(const UsdSkelImagingBlendShapeSchema &shape, size_t points, const std::string &its, Wrong &wrong) {
    const auto moved = ValueOr(shape.GetPointIndices(), VtIntArray());
    if (std::any_of(moved.cbegin(), moved.cend(), [&](int point) { return point < 0 || size_t(point) >= points; })) {
        wrong.push_back(its + " moves points that are not there. They are left out.");
    }
    // Without a list, it moves all points or none.
    const auto fit = [&](size_t steps) {
        return moved.empty() ? steps == points || steps == 0 : steps == moved.size();
    };
    bool fits = fit(Count(shape.GetOffsets()));
    bool has_normals = Count(shape.GetNormalOffsets()) > 0;
    std::set<float> strengths{0, 1};
    for (const TfToken &name : shape.GetInbetweenShapes().GetNames()) {
        const auto between = shape.GetInbetweenShapes().Get(name);
        fits &= fit(Count(between.GetOffsets()));
        has_normals |= Count(between.GetNormalOffsets()) > 0;
        if (!strengths.insert(ValueOr(between.GetWeight(), 0.0f)).second) {
            wrong.push_back(its + " has a step in between, `" + name.GetString() +
                            "`, without a weight of its own. It is left out.");
        }
    }
    if (!fits) {
        wrong.push_back(its + " does not say for each of its points how far it moves. Some stay behind.");
    }
    return has_normals;
}

void LookAtShapes(const HdSceneIndexBase &scene, const UsdSkelImagingBindingSchema &binding, size_t points,
                  bool shows_normals, Wrong &wrong) {
    const auto names = ValueOr(binding.GetBlendShapes(), VtTokenArray());
    const auto paths = ValueOr(binding.GetBlendShapeTargets(), VtArray<SdfPath>());
    if (names.size() != paths.size()) {
        wrong.push_back(TfStringPrintf("It has %zu blend shapes and %zu names for them. The rest is left out.",
                                       paths.size(), names.size()));
    }
    bool has_normals = false;
    std::set<TfToken> known;
    for (size_t i = 0; i < std::min(names.size(), paths.size()); ++i) {
        const std::string its = Called("blend shape", names[i]);
        const auto shape = UsdSkelImagingBlendShapeSchema::GetFromParent(scene.GetPrim(paths[i]).dataSource);
        if (!known.insert(names[i]).second) {
            wrong.push_back(its + " is there twice. Only the first one is shown.");
        } else if (!shape) {
            wrong.push_back(its + " is not in the scene.");
        } else {
            has_normals |= LookAtShape(shape, points, its, wrong);
        }
    }
    if (has_normals && shows_normals) {
        wrong.push_back("Its normals do not follow its blend shapes yet.");
    }
}

// The animations of a skeleton. Each of its copies can have one of its own.
std::set<SdfPath> AnimationsOf(const HdSceneIndexBase &scene, const HdContainerDataSourceHandle &skeleton) {
    std::set<SdfPath> all;
    for (const SdfPath &path : ValueOr(HdInstancedBySchema::GetFromParent(skeleton).GetPaths(), VtArray<SdfPath>())) {
        const auto primvars = HdPrimvarsSchema::GetFromParent(scene.GetPrim(path).dataSource);
        const auto given = primvars.GetPrimvar(UsdSkelTokens->skelAnimationSource).GetPrimvarValue();
        const auto own = ValueOr(HdPathArrayDataSource::Cast(given), VtArray<SdfPath>());
        all.insert(own.cbegin(), own.cend());
    }
    if (all.empty()) {
        all.insert(ValueOr(UsdSkelImagingBindingSchema::GetFromParent(skeleton).GetAnimationSource(), SdfPath()));
    }
    all.erase(SdfPath());
    return all;
}

} // namespace

WhatMoves BonesOf(const HdSceneIndexBase &scene, const SdfPath &path) {
    WhatMoves out;
    Wrong &wrong = out.wrong;
    const HdSceneIndexPrim prim = scene.GetPrim(path);
    const auto binding = UsdSkelImagingBindingSchema::GetFromParent(prim.dataSource);
    const SdfPath skeleton_path = ValueOr(binding.GetSkeleton(), SdfPath());
    // USD only wants to move what is in a `SkelRoot`.
    if (skeleton_path.IsEmpty() || !ValueOr(binding.GetHasSkelRoot(), false)) {
        return out;
    }
    const auto primvars = HdPrimvarsSchema::GetFromParent(prim.dataSource);
    const auto has = [&](const TfToken &name) { return primvars.GetPrimvar(name).IsDefined(); };
    const bool has_bones = has(UsdSkelImagingBindingSchemaTokens->jointIndicesPrimvar) ||
                           has(UsdSkelImagingBindingSchemaTokens->jointWeightsPrimvar);
    if (prim.primType != HdPrimTypeTokens->mesh) {
        if (has_bones) {
            wrong.push_back("Bones move it, which a `" + prim.primType.GetString() +
                            "` does not show yet. It stays where it is.");
        }
        return out;
    }
    const std::string its = Called("skeleton", skeleton_path.GetNameToken());
    const HdContainerDataSourceHandle data = scene.GetPrim(skeleton_path).dataSource;
    const auto skeleton = UsdSkelImagingSkeletonSchema::GetFromParent(data);
    if (!skeleton) {
        wrong.push_back(its + " is not in the scene. Nothing moves it.");
        return out;
    }

    const auto calculation = [&](const TfToken &name) {
        return HdExtComputationSchema::GetFromParent(scene.GetPrim(path.AppendChild(name)).dataSource);
    };
    const auto inputs = calculation(UsdSkelImagingExtComputationNameTokens->pointsAggregatorComputation);
    const auto points_at_rest =
        inputs.GetInputValues().Get(UsdSkelImagingExtAggregatorComputationInputNameTokens->restPoints);
    const size_t points = Count(HdVec3fArrayDataSource::Cast(points_at_rest));
    const bool shows_normals = calculation(UsdSkelImagingExtComputationNameTokens->normalsComputation).IsDefined();
    LookAtShapes(scene, binding, points, shows_normals, wrong);

    const auto bones = ValueOr(skeleton.GetJoints(), VtTokenArray());
    out.animations = AnimationsOf(scene, data);
    bool moves_all = !out.animations.empty();
    for (const SdfPath &each : out.animations) {
        const auto animation = UsdSkelImagingAnimationSchema::GetFromParent(scene.GetPrim(each).dataSource);
        if (!animation) {
            wrong.push_back(Called("animation", each.GetNameToken()) + " is not in the scene.");
        }
        const auto moved = ValueOr(animation.GetJoints(), VtTokenArray());
        moves_all &= std::all_of(bones.cbegin(), bones.cend(), [&](const TfToken &bone) { return Has(moved, bone); });
    }
    if (!has_bones) {
        return out;
    }
    if (Count(skeleton.GetBindTransforms()) != bones.size()) {
        wrong.push_back(its + " does not say where each of its bones was when it got its points. "
                              "It is in the wrong place.");
    }
    if (!moves_all && Count(skeleton.GetRestTransforms()) != bones.size()) {
        wrong.push_back(its + " does not say where each of its bones is when nothing moves it. "
                              "It is in the wrong place.");
    }
    if (!UsdSkelTopology(bones).Validate()) {
        wrong.push_back(its + " has a bone in front of the one that it hangs on. It is in the wrong place.");
    }
    // A mesh can have a list of its own that says which bones its numbers mean.
    std::vector<bool> is_there(bones.size(), true);
    if (const auto own = ValueOr(binding.GetJoints(), VtTokenArray()); !own.empty()) {
        is_there.clear();
        for (const TfToken &bone : own) {
            is_there.push_back(Has(bones, bone));
        }
    }
    LookAtSkin(primvars, points, is_there, wrong);
    return out;
}

Wrong WrongAboutAnimation(const HdSceneIndexBase &scene, const SdfPath &path) {
    Wrong wrong;
    const auto animation = UsdSkelImagingAnimationSchema::GetFromParent(scene.GetPrim(path).dataSource);
    const auto shapes = ValueOr(animation.GetBlendShapes(), VtTokenArray());
    if (shapes.size() != Count(animation.GetBlendShapeWeights()) || Has(shapes, TfToken())) {
        wrong.push_back("It does not have one weight for each of its blend shapes. The rest is left out.");
    }
    const std::set<size_t> counts{Count(animation.GetTranslations()), Count(animation.GetRotations()),
                                  Count(animation.GetScales())};
    // One that says nothing at all may only have blend shapes.
    if (counts != std::set<size_t>{0} && counts != std::set<size_t>{Count(animation.GetJoints())}) {
        wrong.push_back("It does not say for each of its bones how it moves. What is on them is in the wrong place.");
    }
    return wrong;
}

} // namespace n3::hydra
