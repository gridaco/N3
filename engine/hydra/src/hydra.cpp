#include "n3-hydra/src/hydra.h"

#include <limits>
#include <string>
#include <utility>

#include <pxr/base/arch/hash.h>
#include <pxr/base/gf/colorSpace.h>
#include <pxr/base/gf/half.h>
#include <pxr/base/gf/vec2d.h>
#include <pxr/base/gf/vec2f.h>
#include <pxr/base/gf/vec2h.h>
#include <pxr/base/gf/vec2i.h>
#include <pxr/base/gf/vec3d.h>
#include <pxr/base/gf/vec3f.h>
#include <pxr/base/gf/vec3h.h>
#include <pxr/base/gf/vec3i.h>
#include <pxr/base/gf/vec4d.h>
#include <pxr/base/gf/vec4f.h>
#include <pxr/base/gf/vec4h.h>
#include <pxr/base/gf/vec4i.h>
#include <pxr/imaging/hd/basisCurvesSchema.h>
#include <pxr/imaging/hd/cameraSchema.h>
#include <pxr/imaging/hd/capsuleSchema.h>
#include <pxr/imaging/hd/collectionsSchema.h>
#include <pxr/imaging/hd/coneSchema.h>
#include <pxr/imaging/hd/cubeSchema.h>
#include <pxr/imaging/hd/cylinderSchema.h>
#include <pxr/imaging/hd/geomSubsetSchema.h>
#include <pxr/imaging/hd/instancedBySchema.h>
#include <pxr/imaging/hd/instancerTopologySchema.h>
#include <pxr/imaging/hd/lensDistortionSchema.h>
#include <pxr/imaging/hd/light.h>
#include <pxr/imaging/hd/lightSchema.h>
#include <pxr/imaging/hd/materialBindingsSchema.h>
#include <pxr/imaging/hd/materialConnectionSchema.h>
#include <pxr/imaging/hd/materialNetworkSchema.h>
#include <pxr/imaging/hd/materialNodeParameterSchema.h>
#include <pxr/imaging/hd/materialNodeSchema.h>
#include <pxr/imaging/hd/materialSchema.h>
#include <pxr/imaging/hd/meshSchema.h>
#include <pxr/imaging/hd/planeSchema.h>
#include <pxr/imaging/hd/primOriginSchema.h>
#include <pxr/imaging/hd/primvarsSchema.h>
#include <pxr/imaging/hd/purposeSchema.h>
#include <pxr/imaging/hd/retainedDataSource.h>
#include <pxr/imaging/hd/sceneGlobalsSchema.h>
#include <pxr/imaging/hd/sphereSchema.h>
#include <pxr/imaging/hd/tokens.h>
#include <pxr/imaging/hd/visibilitySchema.h>
#include <pxr/imaging/hd/xformSchema.h>
#include <pxr/imaging/hdsi/extComputationPrimvarPruningSceneIndex.h>
#include <pxr/usd/usdLux/blackbody.h>
#include <pxr/usd/usdShade/tokens.h>
#include <pxr/usdImaging/usdImaging/usdRenderSettingsSchema.h>

#include "n3-hydra/src/ask.h"
#include "n3-hydra/src/bones.h"
#include "n3-hydra/src/bridge.rs.h"
#include "n3-hydra/src/watch.h"

using namespace pxr;

namespace n3::hydra {
namespace {

using Moment = HdSampledDataSource::Time;

// Hydra keeps every transform that it worked out for the current frame, and OpenUSD complains
// about a broken one only while it is worked out. This little bit later is the same frame, but
// nothing is kept for it.
constexpr Moment AFRESH = std::numeric_limits<Moment>::min();

template <class Value> Value Named(const HdContainerDataSourceHandle &from, const TfToken &name, Value otherwise) {
    const auto source = HdSampledDataSource::Cast(from->Get(name));
    return source ? source->GetValue(0.0f).GetWithDefault(otherwise) : otherwise;
}

template <class Source> rust::Vec<rust::String> Words(const Source &source) {
    rust::Vec<rust::String> out;
    if (source) {
        // The value has to outlive the loop.
        const auto words = source->GetTypedValue(0.0f);
        for (const auto &word : words) {
            out.push_back(Text(word.GetString()));
        }
    }
    return out;
}

// A list as Rust can look at it, where it is.
template <class Number> rust::Slice<const Number> View(const VtArray<Number> &values) {
    return {values.cdata(), values.size()};
}

rust::Slice<const float> Numbers(const VtVec3fArray &values) {
    return values.empty() ? rust::Slice<const float>()
                          : rust::Slice<const float>(values.cdata()->data(), values.size() * 3);
}

rust::Vec<int32_t> Ints(const VtIntArray &values) { return ints(View(values)); }

rust::Vec<float> Floats(const VtFloatArray &values) { return floats(View(values)); }

// Copies values of this type, whether the file has a list or a single one. Says whether it
// was this type.
template <class Element> bool Copy(const VtValue &value, Values &out) {
    const Element *first;
    size_t count = 1;
    if (value.IsHolding<VtArray<Element>>()) {
        first = value.UncheckedGet<VtArray<Element>>().cdata();
        count = value.UncheckedGet<VtArray<Element>>().size();
    } else if (value.IsHolding<Element>()) {
        first = &value.UncheckedGet<Element>();
    } else {
        return false;
    }
    if constexpr (GfIsGfVec<Element>::value) {
        out.width = Element::dimension;
        if constexpr (std::is_same_v<typename Element::ScalarType, float>) {
            out.numbers = floats({count ? first->data() : nullptr, count * out.width});
            return true;
        } else {
            out.numbers.reserve(count * out.width);
            for (size_t i = 0; i < count * out.width; ++i) {
                out.numbers.push_back(float(first->data()[i]));
            }
        }
    } else {
        out.width = 1;
        out.numbers.reserve(count);
        for (size_t i = 0; i < count; ++i) {
            out.numbers.push_back(float(first[i]));
        }
    }
    return true;
}

// Copies values of whichever of these types they are.
template <class... Elements> bool CopyOneOf(const VtValue &value, Values &out) {
    return (Copy<Elements>(value, out) || ...);
}

// The light's own data leaves the color spaces out. Hydra also describes a light as a
// material, and there each input has one.
rust::String ColorSpaceOfLight(const HdContainerDataSourceHandle &data, const TfToken &color) {
    const auto network = HdMaterialSchema::GetFromParent(data).GetMaterialNetwork();
    const auto shines = network.GetTerminals().Get(HdMaterialTerminalTokens->light);
    const TfToken node = ValueOr(shines.GetUpstreamNodePath(), TfToken());
    return Text(ValueOr(network.GetNodes().Get(node).GetParameters().Get(color).GetColorSpace(), TfToken()).GetString());
}

// Whether a light reaches every object, and every object casts a shadow from it.
bool LightsEverything(const HdContainerDataSourceHandle &data) {
    using Members = SdfPathExpression;
    // What USD writes when nobody chose objects: everything except properties.
    static const Members all = Members::MakeOp(Members::Difference, Members::Everything(), Members("//*.*"));
    const auto collections = HdCollectionsSchema::GetFromParent(data);
    for (const TfToken &name : {HdTokens->lightLink, HdTokens->shadowLink}) {
        if (ValueOr(collections.GetCollection(name).GetMembershipExpression(), all) != all) {
            return false;
        }
    }
    return true;
}

} // namespace

// For points and normals that a skeleton or something else moves, Hydra only has the calculation, which most
// renderers do on the graphics card. This one does it when somebody asks, and hands them on like any others.
Hydra::Hydra(const HdSceneIndexBaseRefPtr &scene, bool shows_cages)
    : given_(scene), scene_(HdSiExtComputationPrimvarPruningSceneIndex::New(scene)), shows_cages_(shows_cages) {}

std::unique_ptr<Watch> Hydra::watch() const { return std::make_unique<Watch>(scene_); }

Prim Hydra::prim(rust::Str path) const {
    Prim out{};
    out.path = rust::String(path.data(), path.size());
    out.visible = true;
    try {
        TfErrorMark errors;
        const HdSceneIndexPrim prim = scene_->GetPrim(PathOf(path));
        out.kind = Text(prim.primType.GetString());
        out.source = Text(HdPrimOriginSchema::GetFromParent(prim.dataSource)
                              .GetOriginPath(HdPrimOriginSchemaTokens->scenePath));
        out.matrix =
            Rows(ValueOr(HdXformSchema::GetFromParent(prim.dataSource).GetMatrix(), GfMatrix4d(1.0), AFRESH));
        out.visible = ValueOr(HdVisibilitySchema::GetFromParent(prim.dataSource).GetVisibility(), true);
        out.purpose = Text(HdPurposeSchema::GetFromParent(prim.dataSource).ResolvePurposeValue().GetString());
        out.material = Text(ValueOr(HdMaterialBindingsSchema::GetFromParent(prim.dataSource)
                                        .GetMaterialBinding(UsdShadeTokens->full)
                                        .GetPath(),
                                    SdfPath()));
        out.gives_light = HdLightSchema::GetFromParent(prim.dataSource).IsDefined();
        const auto copied = HdInstancedBySchema::GetFromParent(prim.dataSource);
        out.instancers = Words(copied.GetPaths());
        out.prototypes = Words(copied.GetPrototypeRoots());
        out.problem = Text(Complaints(errors));
    } catch (const std::exception &error) {
        out.problem = Text(error.what());
    }
    return out;
}

Curves Hydra::curves(rust::Str path) const {
    return OrThrow([&] {
        const auto data = DataAt(*scene_, PathOf(path));
        const auto topology = HdBasisCurvesSchema::GetFromParent(data).GetTopology();
        Curves out{};
        out.counts = Ints(ValueOr(topology.GetCurveVertexCounts(), VtIntArray()));
        out.indices = Ints(ValueOr(topology.GetCurveIndices(), VtIntArray()));
        out.kind = Text(ValueOr(topology.GetType(), TfToken()).GetString());
        out.basis = Text(ValueOr(topology.GetBasis(), TfToken()).GetString());
        out.wrap = Text(ValueOr(topology.GetWrap(), TfToken()).GetString());
        return out;
    });
}

Mesh Hydra::mesh(rust::Str path) const {
    return OrThrow([&] {
        const auto data = DataAt(*scene_, PathOf(path));
        const auto mesh = HdMeshSchema::GetFromParent(data);
        const auto topology = mesh.GetTopology();
        Mesh out{};
        out.counts = Ints(ValueOr(topology.GetFaceVertexCounts(), VtIntArray()));
        out.corners = Ints(ValueOr(topology.GetFaceVertexIndices(), VtIntArray()));
        out.holes = Ints(ValueOr(topology.GetHoleIndices(), VtIntArray()));
        out.left_handed = ValueOr(topology.GetOrientation(), HdTokens->rightHanded) == HdTokens->leftHanded;
        out.smoothing = Text(ValueOr(mesh.GetSubdivisionScheme(), TfToken("none")).GetString());
        out.shows_cage = shows_cages_;
        const auto rules = mesh.GetSubdivisionTags();
        const auto word = [](const HdTokenDataSourceHandle &source, const char *otherwise) {
            return Text(ValueOr(source, TfToken(otherwise)).GetString());
        };
        out.rules.boundary = word(rules.GetInterpolateBoundary(), "edgeAndCorner");
        out.rules.face_varying = word(rules.GetFaceVaryingLinearInterpolation(), "cornersPlus1");
        out.rules.triangles = word(rules.GetTriangleSubdivisionRule(), "catmullClark");
        out.rules.corners = Ints(ValueOr(rules.GetCornerIndices(), VtIntArray()));
        out.rules.corner_sharpness = Floats(ValueOr(rules.GetCornerSharpnesses(), VtFloatArray()));
        out.rules.creases = Ints(ValueOr(rules.GetCreaseIndices(), VtIntArray()));
        out.rules.crease_lengths = Ints(ValueOr(rules.GetCreaseLengths(), VtIntArray()));
        out.rules.crease_sharpness = Floats(ValueOr(rules.GetCreaseSharpnesses(), VtFloatArray()));
        return out;
    });
}

Solid Hydra::solid(rust::Str path) const {
    return OrThrow([&] {
        const auto data = DataAt(*scene_, PathOf(path));
        Solid out{};
        const auto axis = [&](const HdTokenDataSourceHandle &source) {
            out.axis = Text(ValueOr(source, TfToken("Z")).GetString());
        };
        const auto round = [&](const auto &schema) {
            const double radius = ValueOr(schema.GetRadius(), 0.0);
            out.height = ValueOr(schema.GetHeight(), 0.0);
            out.radius_top = ValueOr(schema.GetRadiusTop(), radius);
            out.radius_bottom = ValueOr(schema.GetRadiusBottom(), radius);
            axis(schema.GetAxis());
        };
        if (const auto sphere = HdSphereSchema::GetFromParent(data)) {
            out.radius_top = out.radius_bottom = ValueOr(sphere.GetRadius(), 0.0);
        } else if (const auto cube = HdCubeSchema::GetFromParent(data)) {
            out.size = ValueOr(cube.GetSize(), 0.0);
        } else if (const auto cylinder = HdCylinderSchema::GetFromParent(data)) {
            round(cylinder);
        } else if (const auto capsule = HdCapsuleSchema::GetFromParent(data)) {
            round(capsule);
        } else if (const auto cone = HdConeSchema::GetFromParent(data)) {
            out.height = ValueOr(cone.GetHeight(), 0.0);
            out.radius_bottom = ValueOr(cone.GetRadius(), 0.0);
            axis(cone.GetAxis());
        } else if (const auto plane = HdPlaneSchema::GetFromParent(data)) {
            out.width = ValueOr(plane.GetWidth(), 0.0);
            out.length = ValueOr(plane.GetLength(), 0.0);
            axis(plane.GetAxis());
        }
        return out;
    });
}

rust::Vec<int32_t> Hydra::faces(rust::Str part) const {
    return OrThrow([&] {
        const auto subset = HdGeomSubsetSchema::GetFromParent(DataAt(*scene_, PathOf(part)));
        const TfToken type = ValueOr(subset.GetType(), TfToken());
        if (type != HdGeomSubsetSchemaTokens->typeFaceSet) {
            throw std::runtime_error("it is made of something else than faces");
        }
        return Ints(ValueOr(subset.GetIndices(), VtIntArray()));
    });
}

std::unique_ptr<Primvars> Hydra::primvars(rust::Str path, rust::Slice<const rust::Str> names) const {
    return OrThrow([&] { return std::make_unique<Primvars>(DataAt(*scene_, PathOf(path)), names); });
}

Bones Hydra::bones(rust::Str path) const {
    return OrThrow([&] {
        const WhatMoves found = BonesOf(*scene_, PathOf(path));
        return Bones{Texts(found.wrong), Text(found.animation)};
    });
}

rust::Vec<rust::String> Hydra::wrong_about_animation(rust::Str path) const {
    return OrThrow([&] { return Texts(WrongAboutAnimation(*scene_, PathOf(path))); });
}

Primvars::Primvars(const HdContainerDataSourceHandle &thing, rust::Slice<const rust::Str> names) {
    const auto &words = *HdPrimvarSchemaTokens;
    const auto given = HdPrimvarsSchema::GetFromParent(thing);
    for (const rust::Str word : names) {
        const TfToken name{std::string(word)};
        const HdPrimvarSchema primvar = given.GetPrimvar(name);
        Primvar one;
        one.name = name;
        if (!primvar.IsIndexed()) {
            const auto values = primvar.GetFlattenedPrimvarValue();
            if (!values) {
                continue;
            }
            one.value = values->GetValue(0.0f);
        } else {
            one.value = primvar.GetIndexedPrimvarValue()->GetValue(0.0f);
            one.indices = ValueOr(primvar.GetIndices(), VtIntArray());
            // Spreading them out takes time, so that waits until somebody wants them. OpenUSD
            // does it, but may only see the values that belong to the indices: a mesh can have
            // `normals` and `primvars:normals`, and the second ones count. When only these have
            // indices, the values of the first lie next to them, and OpenUSD would prefer those.
            const auto &all = primvar.GetContainer();
            const HdPrimvarSchema with_indices(HdRetainedContainerDataSource::New(
                words.indexedPrimvarValue, all->Get(words.indexedPrimvarValue), words.indices, all->Get(words.indices)));
            one.spread_out = with_indices.GetFlattenedPrimvarValue();
        }
        one.spread = ValueOr(primvar.GetInterpolation(), TfToken());
        one.color_space = ValueOr(primvar.GetColorSpace(), TfToken());
        if (!one.value.IsEmpty()) {
            all_.push_back(std::move(one));
        }
    }
}

const Primvars::Primvar &Primvars::named(rust::Str name) const {
    static const Primvar nothing;
    const std::string word(name);
    for (const Primvar &primvar : all_) {
        if (primvar.name == word) {
            return primvar;
        }
    }
    return nothing;
}

bool Primvars::same(const Primvars &other, rust::Str name) const {
    const Primvar &a = named(name);
    const Primvar &b = other.named(name);
    // Quick when nothing has changed: a scene hands out the same memory then.
    return a.spread == b.spread && a.color_space == b.color_space && a.indices == b.indices && a.value == b.value;
}

size_t Primvars::count(rust::Str name) const { return named(name).value.GetArraySize(); }

Values Primvars::values(rust::Str name) const {
    return OrThrow([&] {
        Values out{};
        const Primvar &primvar = named(name);
        if (primvar.value.IsEmpty()) {
            return out;
        }
        if (HasWrongIndex(primvar.indices, primvar.value.GetArraySize())) {
            throw std::runtime_error("Some of their indices mean nothing");
        }
        const VtValue value = primvar.spread_out ? primvar.spread_out->GetValue(0.0f) : primvar.value;
        if (!CopyOneOf<float, GfVec2f, GfVec3f, GfVec4f, double, GfVec2d, GfVec3d, GfVec4d, GfHalf, GfVec2h, GfVec3h,
                       GfVec4h, int, GfVec2i, GfVec3i, GfVec4i, bool, unsigned char, unsigned, int64_t, uint64_t>(
                value, out)) {
            throw std::runtime_error("They are of the type " + value.GetTypeName());
        }
        out.spread = Text(primvar.spread.GetString());
        out.color_space = Text(primvar.color_space.GetString());
        return out;
    });
}

rust::Vec<int32_t> Primvars::indices(rust::Str name) const { return Ints(named(name).indices); }

Topology Hydra::topology(rust::Str instancer) const {
    return OrThrow([&] {
        const auto topology = HdInstancerTopologySchema::GetFromParent(DataAt(*scene_, PathOf(instancer)));
        const auto prototypes = ValueOr(topology.GetPrototypes(), VtArray<SdfPath>());
        const auto entries = topology.GetInstanceIndices();
        Topology out{};
        for (size_t place = 0; place < prototypes.size() && place < entries.GetNumElements(); ++place) {
            const VtIntArray list = ValueOr(entries.GetElement(place), VtIntArray());
            out.prototypes.push_back({Text(prototypes[place]), places(View(list))});
        }
        out.instances = Words(topology.GetInstanceLocations());
        return out;
    });
}

rust::Vec<bool> Hydra::shown(rust::Str instancer) const {
    return OrThrow([&] {
        const auto topology = HdInstancerTopologySchema::GetFromParent(DataAt(*scene_, PathOf(instancer)));
        const VtBoolArray mask = ValueOr(topology.GetMask(), VtBoolArray());
        return bools({mask.cdata(), mask.size()});
    });
}

std::unique_ptr<Steps> Hydra::steps(rust::Str instancer) const {
    return OrThrow([&] { return std::make_unique<Steps>(DataAt(*scene_, PathOf(instancer))); });
}

Steps::Steps(const HdContainerDataSourceHandle &instancer) {
    const auto primvars = HdPrimvarsSchema::GetFromParent(instancer);
    const auto read = [&](const TfToken &name, auto &...lists) {
        const auto source = primvars.GetPrimvar(name).GetPrimvarValue();
        const VtValue value = source ? source->GetValue(0.0f) : VtValue();
        ((lists = value.GetWithDefault(std::decay_t<decltype(lists)>())), ...);
    };
    read(HdInstancerTokens->instanceTranslations, translations_);
    read(HdInstancerTokens->instanceRotations, half_turns_, float_turns_);
    read(HdInstancerTokens->instanceScales, scales_);
    read(HdInstancerTokens->instanceTransforms, matrices_);
}

rust::Slice<const float> Steps::translations() const { return Numbers(translations_); }

rust::Slice<const float> Steps::scales() const { return Numbers(scales_); }

rust::Slice<const double> Steps::matrices() const {
    return matrices_.empty() ? rust::Slice<const double>()
                             : rust::Slice<const double>(matrices_.cdata()->data(), matrices_.size() * 16);
}

size_t Steps::turns() const { return half_turns_.size() + float_turns_.size(); }

std::array<float, 4> Steps::turn(size_t place) const {
    if (place >= turns()) {
        throw std::out_of_range("There are fewer turns than copies");
    }
    const auto parts = [](const auto &turn) -> std::array<float, 4> {
        const auto &axis = turn.GetImaginary();
        return {float(axis[0]), float(axis[1]), float(axis[2]), float(turn.GetReal())};
    };
    return half_turns_.empty() ? parts(float_turns_.cdata()[place]) : parts(half_turns_.cdata()[place]);
}

rust::Slice<const uint8_t> Steps::turns_as_bytes() const {
    const auto bytes = [](const auto &list) -> rust::Slice<const uint8_t> {
        return {reinterpret_cast<const uint8_t *>(list.cdata()), list.size() * sizeof(*list.cdata())};
    };
    return half_turns_.empty() ? bytes(float_turns_) : bytes(half_turns_);
}

Light Hydra::light(rust::Str path) const {
    return OrThrow([&] {
        const auto data = DataAt(*scene_, PathOf(path));
        const auto light = HdLightSchema::GetFromParent(data).GetContainer();
        if (!light) {
            throw std::runtime_error("Hydra has no light at " + std::string(path));
        }
        const auto number = [&](const TfToken &name, float otherwise) { return Named(light, name, otherwise); };
        const auto color = [&](const TfToken &name, float otherwise) {
            const GfVec3f value = Named(light, name, GfVec3f(otherwise));
            return std::array{value[0], value[1], value[2]};
        };
        const auto count = [&](const TfToken &name) { return Named(light, name, SdfPathVector()).size(); };
        Light out{};
        out.color = color(HdLightTokens->color, 1.0f);
        out.color_space = ColorSpaceOfLight(data, HdLightTokens->color);
        out.intensity = number(HdLightTokens->intensity, 1.0f);
        out.exposure = number(HdLightTokens->exposure, 0.0f);
        out.use_temperature = Named(light, HdLightTokens->enableColorTemperature, false);
        out.temperature = number(HdLightTokens->colorTemperature, 6500.0f);
        out.normalize = Named(light, HdLightTokens->normalize, false);
        out.width = number(HdLightTokens->width, 1.0f);
        out.height = number(HdLightTokens->height, 1.0f);
        out.radius = number(HdLightTokens->radius, 0.5f);
        out.length = number(HdLightTokens->length, 1.0f);
        out.angle = number(HdLightTokens->angle, 0.53f);
        // USD only gives a cone to lights with a `ShapingAPI`.
        out.cone_angle = number(HdLightTokens->shapingConeAngle, 180.0f);
        out.cone_softness = number(HdLightTokens->shapingConeSoftness, 0.0f);
        out.focus = number(HdLightTokens->shapingFocus, 0.0f);
        out.focus_tint = color(HdLightTokens->shapingFocusTint, 0.0f);
        out.focus_tint_space = ColorSpaceOfLight(data, HdLightTokens->shapingFocusTint);
        // Not a USD setting. Programs that host Hydra switch it, usdview for example.
        out.seen_by_camera = Named(light, TfToken("cameraVisibility"), true);
        out.dome_matrix = Rows(Named(light, HdLightTokens->domeOffset, GfMatrix4d(1.0)));
        const auto picture = Named(light, HdLightTokens->textureFile, SdfAssetPath());
        out.picture_is_found = !picture.GetResolvedPath().empty();
        out.picture = Text(out.picture_is_found ? picture.GetResolvedPath() : picture.GetAssetPath());
        out.picture_space = ColorSpaceOfLight(data, HdLightTokens->textureFile);
        out.picture_format = Text(Named(light, HdLightTokens->textureFormat, TfToken()).GetString());
        out.ies_profile = Text(Named(light, HdLightTokens->shapingIesFile, SdfAssetPath()).GetAssetPath());
        out.diffuse = number(HdLightTokens->diffuse, 1.0f);
        out.specular = number(HdLightTokens->specular, 1.0f);
        out.casts_shadows = Named(light, HdLightTokens->shadowEnable, true);
        out.changes_shadows = Named(light, HdLightTokens->shadowColor, GfVec3f(0.0f)) != GfVec3f(0.0f) ||
                              number(HdLightTokens->shadowDistance, -1.0f) >= 0.0f;
        out.links_objects = !LightsEverything(data);
        out.filters = count(HdTokens->filters);
        out.portals = count(HdTokens->portals);
        return out;
    });
}

Camera Hydra::camera(rust::Str path) const {
    return OrThrow([&] {
        const auto camera = HdCameraSchema::GetFromParent(DataAt(*scene_, PathOf(path)));
        Camera out{};
        out.orthographic =
            ValueOr(camera.GetProjection(), HdCameraSchemaTokens->perspective) == HdCameraSchemaTokens->orthographic;
        out.horizontal_aperture = ValueOr(camera.GetHorizontalAperture(), 0.0f);
        out.vertical_aperture = ValueOr(camera.GetVerticalAperture(), 0.0f);
        out.horizontal_offset = ValueOr(camera.GetHorizontalApertureOffset(), 0.0f);
        out.vertical_offset = ValueOr(camera.GetVerticalApertureOffset(), 0.0f);
        out.focal_length = ValueOr(camera.GetFocalLength(), 0.0f);
        const GfVec2f range = ValueOr(camera.GetClippingRange(), GfVec2f(0.0f));
        out.near = range[0];
        out.far = range[1];
        out.exposure = ValueOr(camera.GetLinearExposureScale(), 1.0f);
        out.f_stop = ValueOr(camera.GetFStop(), 0.0f);
        out.focus_distance = ValueOr(camera.GetFocusDistance(), 0.0f);
        out.shutter_open = ValueOr(camera.GetShutterOpen(), 0.0);
        out.shutter_close = ValueOr(camera.GetShutterClose(), 0.0);
        out.clipping_planes = ValueOr(camera.GetClippingPlanes(), VtArray<GfVec4d>()).size();
        out.lens_distortion = Text(ValueOr(camera.GetLensDistortion().GetType(), TfToken()).GetString());
        return out;
    });
}

RenderSettings Hydra::render_settings() const {
    return OrThrow([&] {
        RenderSettings out{};
        const SdfPath path =
            ValueOr(HdSceneGlobalsSchema::GetFromSceneIndex(scene_).GetActiveRenderSettingsPrim(), SdfPath());
        if (path.IsEmpty()) {
            return out;
        }
        const auto settings = UsdImagingUsdRenderSettingsSchema::GetFromParent(DataAt(*scene_, path));
        if (!settings.IsDefined()) {
            throw std::runtime_error("There are no render settings at " + path.GetString());
        }
        out.path = Text(path.GetString());
        out.camera = Text(ValueOr(settings.GetCamera(), SdfPath()).GetString());
        const GfVec2i size = ValueOr(settings.GetResolution(), GfVec2i(0));
        out.width = size[0];
        out.height = size[1];
        out.conform = Text(
            ValueOr(settings.GetAspectRatioConformPolicy(), HdAspectRatioConformPolicyTokens->expandAperture)
                .GetString());
        out.pixel_aspect_ratio = ValueOr(settings.GetPixelAspectRatio(), 1.0f);
        const GfVec4f window = ValueOr(settings.GetDataWindowNDC(), GfVec4f(0.0f, 0.0f, 1.0f, 1.0f));
        std::copy_n(window.data(), 4, out.data_window.begin());
        out.products = ValueOr(settings.GetProducts(), VtArray<SdfPath>()).size();
        out.purposes = Words(settings.GetIncludedPurposes());
        out.material_purposes = Words(settings.GetMaterialBindingPurposes());
        out.color_space = Text(ValueOr(settings.GetRenderingColorSpace(), TfToken()).GetString());
        return out;
    });
}

std::array<float, 3> color_of_temperature(float kelvin) {
    const GfVec3f color = UsdLuxBlackbodyTemperatureAsRgb(kelvin);
    return {color[0], color[1], color[2]};
}

bool make_linear_rec709(rust::Slice<float> colors, rust::Str from) {
    const TfToken name{std::string(from)};
    if (!GfColorSpace::IsValid(name)) {
        return false;
    }
    if (!colors.empty()) {
        // The header calls the argument the source, but it is where the colors go.
        const GfColorSpace ours(GfColorSpaceNames->LinearRec709);
        GfColorSpace(name).ConvertRGBSpan(ours, {colors.data(), colors.size()});
    }
    return true;
}

std::array<uint64_t, 2> fingerprint(rust::Slice<const uint8_t> bytes, std::array<uint64_t, 2> before) {
    const char *data = reinterpret_cast<const char *>(bytes.data());
    return {ArchHash64(data, bytes.size(), before[0]), ArchHash64(data, bytes.size(), before[1])};
}

} // namespace n3::hydra
