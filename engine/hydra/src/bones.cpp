#include "n3-hydra/src/bones.h"

#include <algorithm>
#include <set>

#include <pxr/base/gf/math.h>
#include <pxr/imaging/hd/extComputationSchema.h>
#include <pxr/imaging/hd/meshSchema.h>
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

// The points that the faces of a mesh have. Nobody sees where the others are.
std::vector<bool> SeenPoints(const HdMeshSchema &mesh, size_t points) {
    std::vector<bool> is_seen(points);
    for (const int point : ValueOr(mesh.GetTopology().GetFaceVertexIndices(), VtIntArray())) {
        if (point >= 0 && size_t(point) < points) {
            is_seen[point] = true;
        }
    }
    return is_seen;
}

// Which bones hold the points of a mesh, and how much. `is_there` says it for each bone that can be named.
void LookAtSkin(const HdPrimvarsSchema &primvars, const std::vector<bool> &is_seen, const std::vector<bool> &is_there,
                Wrong &wrong) {
    const auto holds = primvars.GetPrimvar(UsdSkelImagingBindingSchemaTokens->jointIndicesPrimvar);
    const auto how_much = primvars.GetPrimvar(UsdSkelImagingBindingSchemaTokens->jointWeightsPrimvar);
    const auto bones = ValueOr(HdIntArrayDataSource::Cast(holds.GetPrimvarValue()), VtIntArray());
    const auto weights = ValueOr(HdFloatArrayDataSource::Cast(how_much.GetPrimvarValue()), VtFloatArray());
    if (bones.empty() && weights.empty()) {
        wrong.push_back("It does not say which bones hold it, or in a way that nobody can read. They do not move it.");
        return;
    }
    // Otherwise the same bones hold all points.
    const bool each_point = ValueOr(holds.GetInterpolation(), TfToken()) != HdPrimvarSchemaTokens->constant;
    const size_t points = is_seen.size();
    const size_t places = each_point ? points : 1;
    const size_t said = std::max(ValueOr(how_much.GetElementSize(), 1), 0);
    const size_t in_each = each_point || said == 0 ? said : bones.size();
    if (bones.size() != weights.size() || bones.size() != places * in_each) {
        wrong.push_back(TfStringPrintf("It has %zu bones and %zu weights for %zu points, which does not fit. "
                                       "It is in the wrong place.",
                                       bones.size(), weights.size(), points));
        return;
    }
    const auto bound_at = primvars.GetPrimvar(UsdSkelImagingBindingSchemaTokens->geomBindTransformPrimvar);
    if (ValueOr(HdMatrixDataSource::Cast(bound_at.GetPrimvarValue()), GfMatrix4d(1.0)) == GfMatrix4d(0.0)) {
        wrong.push_back("Its `skel:geomBindTransform` is no matrix. It falls onto one place.");
    }
    const auto how = primvars.GetPrimvar(UsdSkelImagingBindingSchemaTokens->skinningMethodPrimvar);
    const auto method = ValueOr(HdTokenDataSource::Cast(how.GetPrimvarValue()), UsdSkelTokens->classicLinear);
    if (method != UsdSkelTokens->classicLinear && method != UsdSkelTokens->dualQuaternion) {
        wrong.push_back(TfStringPrintf("USD has no `%s` for the way in which bones bend it. "
                                       "They do it in the usual way.",
                                       method.GetText()));
    }
    size_t lost = 0;
    size_t loose = 0;
    for (size_t place = 0; place < places; ++place) {
        const bool matters = !each_point || is_seen[place];
        bool is_lost = false;
        float held = 0;
        for (size_t i = place * in_each; i < (place + 1) * in_each; ++i) {
            const int bone = bones[i];
            // OpenUSD gives up at such a number, even without any weight, and leaves out the next points too.
            const bool is_none = bone < 0 || size_t(bone) >= is_there.size();
            is_lost |= is_none || (matters && !is_there[bone] && weights[i] != 0);
            held += weights[i];
        }
        lost += is_lost;
        // A dual quaternion leaves such points where they are.
        loose += matters && held == 0 && method != UsdSkelTokens->dualQuaternion;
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
    const auto normals = ValueOr(primvars.GetPrimvar(HdPrimvarsSchemaTokens->normals).GetInterpolation(), TfToken());
    if (each_point && (normals == HdPrimvarSchemaTokens->constant || normals == HdPrimvarSchemaTokens->uniform)) {
        wrong.push_back("Its normals do not follow its bones, because they do not belong to its points.");
    }
}

// Returns whether it also turns normals.
bool LookAtShape(const UsdSkelImagingBlendShapeSchema &shape, size_t points, const std::string &its, Wrong &wrong) {
    const auto moved = ValueOr(shape.GetPointIndices(), VtIntArray());
    if (std::any_of(moved.cbegin(), moved.cend(), [&](int point) { return point < 0 || size_t(point) >= points; })) {
        wrong.push_back(its + " moves points that are not there. They are left out.");
    }
    bool fits = true;
    bool has_normals = false;
    const auto look = [&](const auto &step) {
        const auto normals = ValueOr(step.GetNormalOffsets(), VtVec3fArray());
        const auto turns = [](const GfVec3f &normal) { return normal != GfVec3f(0); };
        has_normals |= std::any_of(normals.cbegin(), normals.cend(), turns);
        const size_t steps = Count(step.GetOffsets());
        // One without steps can still have normals. Otherwise it moves the points of its list, or all.
        const bool may_be_empty = moved.empty() || !normals.empty();
        fits &= steps == 0 ? may_be_empty : steps == (moved.empty() ? points : moved.size());
    };
    look(shape);
    std::vector<float> weights{0, 1};
    for (const TfToken &name : shape.GetInbetweenShapes().GetNames()) {
        const auto between = shape.GetInbetweenShapes().Get(name);
        look(between);
        const float weight = ValueOr(between.GetWeight(), 0.0f);
        const auto is_same = [&](float other) { return GfIsClose(weight, other, 1e-6); };
        if (std::any_of(weights.cbegin(), weights.cend(), is_same)) {
            wrong.push_back(its + " has a step in between, `" + name.GetString() +
                            "`, without a weight of its own. It is left out.");
        }
        weights.push_back(weight);
    }
    if (!fits) {
        wrong.push_back(its + " does not say for each of its points how far it moves. Some stay behind.");
    }
    return has_normals;
}

// `moving` are the names of those that the animation moves. Returns whether one of them also turns normals.
bool LookAtShapes(const HdSceneIndexBase &scene, const UsdSkelImagingBindingSchema &binding, size_t points,
                  const VtTokenArray &moving, Wrong &wrong) {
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
        } else if (LookAtShape(shape, points, its, wrong)) {
            has_normals |= Has(moving, names[i]);
        }
    }
    return has_normals;
}

// For how many bones an animation says how they move. It is only one number when all fits together.
std::set<size_t> CountsOfMoves(const UsdSkelImagingAnimationSchema &animation) {
    return {Count(animation.GetTranslations()), Count(animation.GetRotations()), Count(animation.GetScales())};
}

void LookAtSkeleton(const UsdSkelImagingSkeletonSchema &skeleton, const UsdSkelImagingAnimationSchema &animation,
                    const std::string &its, Wrong &wrong) {
    const auto bones = ValueOr(skeleton.GetJoints(), VtTokenArray());
    if (Count(skeleton.GetBindTransforms()) != bones.size()) {
        wrong.push_back(its + " does not say where each of its bones was when it got its points. "
                              "It is in the wrong place.");
    }
    const auto moved = ValueOr(animation.GetJoints(), VtTokenArray());
    const bool moves_all =
        CountsOfMoves(animation) == std::set<size_t>{moved.size()} &&
        std::all_of(bones.cbegin(), bones.cend(), [&](const TfToken &bone) { return Has(moved, bone); });
    if (!moves_all && Count(skeleton.GetRestTransforms()) != bones.size()) {
        wrong.push_back(its + " does not say where each of its bones is when nothing moves it. "
                              "It is in the wrong place.");
    }
    const auto is_path = [](const TfToken &bone) { return SdfPath::IsValidPathString(bone.GetString()); };
    if (!std::all_of(bones.cbegin(), bones.cend(), is_path)) {
        wrong.push_back(its + " has a bone with a name that USD does not allow. Nobody knows which one it hangs on.");
    } else if (!UsdSkelTopology(bones).Validate()) {
        wrong.push_back(its + " has a bone in front of the one that it hangs on. It is in the wrong place.");
    }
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
    if (!has_bones && Count(binding.GetBlendShapes()) == 0 && Count(binding.GetBlendShapeTargets()) == 0) {
        return out; // it is only beside something that they move
    }
    const std::string its = Called("skeleton", skeleton_path.GetNameToken());
    const HdContainerDataSourceHandle data = scene.GetPrim(skeleton_path).dataSource;
    const auto skeleton = UsdSkelImagingSkeletonSchema::GetFromParent(data);
    if (!skeleton) {
        wrong.push_back(its + " is not in the scene. Nothing moves it.");
        return out;
    }
    out.animation = ValueOr(UsdSkelImagingBindingSchema::GetFromParent(data).GetAnimationSource(), SdfPath());
    const auto animation = UsdSkelImagingAnimationSchema::GetFromParent(
        out.animation.IsEmpty() ? nullptr : scene.GetPrim(out.animation).dataSource);
    if (!out.animation.IsEmpty() && !animation) {
        wrong.push_back(Called("animation", out.animation.GetNameToken()) + " is not in the scene.");
    }

    // The mesh itself has them at their place in this frame.
    const SdfPath calculation = path.AppendChild(UsdSkelImagingExtComputationNameTokens->pointsAggregatorComputation);
    const auto inputs = HdExtComputationSchema::GetFromParent(scene.GetPrim(calculation).dataSource);
    const auto points_at_rest =
        inputs.GetInputValues().Get(UsdSkelImagingExtAggregatorComputationInputNameTokens->restPoints);
    const size_t points = Count(HdVec3fArrayDataSource::Cast(points_at_rest));
    const auto moving = ValueOr(animation.GetBlendShapes(), VtTokenArray());
    // Smooth ones have no normals of their own.
    if (LookAtShapes(scene, binding, points, moving, wrong) && has(HdPrimvarsSchemaTokens->normals)) {
        wrong.push_back("Its normals do not follow its blend shapes yet.");
    }
    if (!has_bones) {
        return out;
    }
    LookAtSkeleton(skeleton, animation, its, wrong);
    // A mesh can have a list of its own that says which bones its numbers mean.
    const auto bones = ValueOr(skeleton.GetJoints(), VtTokenArray());
    std::vector<bool> is_there(bones.size(), true);
    if (const auto own = ValueOr(binding.GetJoints(), VtTokenArray()); !own.empty()) {
        is_there.clear();
        for (const TfToken &bone : own) {
            is_there.push_back(Has(bones, bone));
        }
    }
    LookAtSkin(primvars, SeenPoints(HdMeshSchema::GetFromParent(prim.dataSource), points), is_there, wrong);
    return out;
}

Wrong WrongAboutAnimation(const HdSceneIndexBase &scene, const SdfPath &path) {
    Wrong wrong;
    const auto animation = UsdSkelImagingAnimationSchema::GetFromParent(scene.GetPrim(path).dataSource);
    const auto shapes = ValueOr(animation.GetBlendShapes(), VtTokenArray());
    if (shapes.size() != Count(animation.GetBlendShapeWeights()) || Has(shapes, TfToken())) {
        wrong.push_back("It does not have one weight for each of its blend shapes. The rest is left out.");
    }
    if (CountsOfMoves(animation) != std::set<size_t>{Count(animation.GetJoints())}) {
        wrong.push_back("It does not say for each of its bones how it moves. What is on them is in the wrong place.");
    }
    return wrong;
}

} // namespace n3::hydra
