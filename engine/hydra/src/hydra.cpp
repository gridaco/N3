#include "n3-hydra/src/hydra.h"

#include <limits>
#include <set>
#include <stdexcept>
#include <string>
#include <utility>

#include <pxr/base/gf/colorSpace.h>
#include <pxr/base/tf/errorMark.h>
#include <pxr/base/tf/stringUtils.h>
#include <pxr/imaging/hd/cameraSchema.h>
#include <pxr/imaging/hd/capsuleSchema.h>
#include <pxr/imaging/hd/collectionsSchema.h>
#include <pxr/imaging/hd/coneSchema.h>
#include <pxr/imaging/hd/cubeSchema.h>
#include <pxr/imaging/hd/cylinderSchema.h>
#include <pxr/imaging/hd/extComputationPrimvarsSchema.h>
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
#include <pxr/imaging/hd/sceneIndexPrimView.h>
#include <pxr/imaging/hd/sphereSchema.h>
#include <pxr/imaging/hd/tokens.h>
#include <pxr/imaging/hd/visibilitySchema.h>
#include <pxr/imaging/hd/xformSchema.h>
#include <pxr/usd/pcp/errors.h>
#include <pxr/usd/usdGeom/metrics.h>
#include <pxr/usd/usdLux/blackbody.h>
#include <pxr/usd/usdShade/tokens.h>
#include <pxr/usdImaging/usdImaging/sceneIndexCreateArgsSchema.h>
#include <pxr/usdImaging/usdImaging/usdRenderSettingsSchema.h>

#include "n3-hydra/src/bridge.rs.h"

using namespace pxr;

namespace n3::hydra {
namespace {

rust::String Text(const std::string &text) {
    // File names can hold bytes that are not UTF-8, which Rust refuses.
    return rust::String::lossy(text);
}

SdfPath PathOf(rust::Str path) { return SdfPath(std::string(path)); }

using Moment = HdSampledDataSource::Time;

// Hydra keeps every transform that it worked out for the current frame, and OpenUSD complains
// about a broken one only while it is worked out. This little bit later is the same frame, but
// nothing is kept for it.
constexpr Moment AFRESH = std::numeric_limits<Moment>::min();

// The value of a data source, or what holds when the scene says nothing.
template <class Source, class Value> Value ValueOr(const Source &source, Value otherwise, Moment moment = 0.0f) {
    return source ? Value(source->GetTypedValue(moment)) : otherwise;
}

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

rust::Vec<int32_t> Ints(const VtIntArray &values) { return ints({values.cdata(), values.size()}); }

template <class Vector> rust::Vec<float> Floats(const VtArray<Vector> &values) {
    if (values.empty()) {
        return {};
    }
    return floats({values.cdata()->data(), values.size() * Vector::dimension});
}

std::array<double, 16> Rows(const GfMatrix4d &matrix) {
    std::array<double, 16> rows;
    std::copy_n(matrix.data(), 16, rows.begin());
    return rows;
}

// What OpenUSD has complained about since the mark was set. Empty when all went well.
std::string Complaints(TfErrorMark &errors) {
    std::set<std::string> said; // often the same thing several times
    std::string text;
    for (const TfError &error : errors) {
        const std::string words = TfStringTrimRight(error.GetCommentary(), ".");
        if (said.insert(words).second) {
            text += (text.empty() ? "" : "; ") + words;
        }
    }
    errors.Clear();
    return text;
}

// Runs something that asks OpenUSD, and turns complaints into an exception.
template <class Ask> auto OrThrow(Ask ask) {
    TfErrorMark errors;
    auto answer = ask();
    if (!errors.IsClean()) {
        throw std::runtime_error(Complaints(errors));
    }
    return answer;
}

HdContainerDataSourceHandle DataAt(const HdSceneIndexBase &scene, const SdfPath &path) {
    const HdSceneIndexPrim prim = scene.GetPrim(path);
    if (!prim.dataSource) {
        throw std::runtime_error("Hydra has nothing at " + path.GetString());
    }
    return prim.dataSource;
}

Prim Describe(const HdSceneIndexBase &scene, const SdfPath &path) {
    TfErrorMark errors;
    const HdSceneIndexPrim prim = scene.GetPrim(path);
    Prim out{};
    out.path = Text(path.GetString());
    out.kind = Text(prim.primType.GetString());
    out.source = Text(HdPrimOriginSchema::GetFromParent(prim.dataSource)
                          .GetOriginPath(HdPrimOriginSchemaTokens->scenePath)
                          .GetString());
    out.matrix = Rows(ValueOr(HdXformSchema::GetFromParent(prim.dataSource).GetMatrix(), GfMatrix4d(1.0), AFRESH));
    out.visible = ValueOr(HdVisibilitySchema::GetFromParent(prim.dataSource).GetVisibility(), true);
    out.purpose = Text(HdPurposeSchema::GetFromParent(prim.dataSource).ResolvePurposeValue().GetString());
    out.material = Text(ValueOr(HdMaterialBindingsSchema::GetFromParent(prim.dataSource)
                                    .GetMaterialBinding(UsdShadeTokens->full)
                                    .GetPath(),
                                SdfPath())
                            .GetString());
    out.gives_light = HdLightSchema::GetFromParent(prim.dataSource).IsDefined();
    const auto copied = HdInstancedBySchema::GetFromParent(prim.dataSource);
    out.instancers = Words(copied.GetPaths());
    out.prototypes = Words(copied.GetPrototypeRoots());
    out.problem = Text(Complaints(errors));
    return out;
}

// The values of a primvar in the wanted type, whether the file has a list or a single one.
template <class Element> VtArray<Element> ListOf(const VtValue &value, const std::string &name) {
    if (value.CanCast<VtArray<Element>>()) {
        return VtValue::Cast<VtArray<Element>>(value).template UncheckedGet<VtArray<Element>>();
    }
    if (value.CanCast<Element>()) {
        return {VtValue::Cast<Element>(value).template UncheckedGet<Element>()};
    }
    throw std::runtime_error(name + " holds values of the type " + value.GetTypeName());
}

template <class Element>
VtArray<Element> Primvar(const HdSceneIndexBase &scene, rust::Str path, rust::Str name, Values &out) {
    const auto all = HdPrimvarsSchema::GetFromParent(DataAt(scene, PathOf(path)));
    const std::string word(name);
    const HdPrimvarSchema primvar = all.GetPrimvar(TfToken(word));
    const auto source = primvar.GetFlattenedPrimvarValue();
    if (!source) {
        return {};
    }
    const VtValue value = source->GetValue(0.0f);
    if (value.IsEmpty()) {
        return {};
    }
    out.spread = Text(ValueOr(primvar.GetInterpolation(), TfToken()).GetString());
    out.color_space = Text(ValueOr(primvar.GetColorSpace(), TfToken()).GetString());
    return ListOf<Element>(value, word);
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

Scene::Scene(const UsdStageRefPtr &stage) : stage_(stage) {
    hydra_ = UsdImagingSceneIndex::New(HdRetainedContainerDataSource::New(
        UsdImagingSceneIndexCreateArgsSchema::GetSchemaToken(),
        UsdImagingSceneIndexCreateArgsSchema::Builder()
            .SetStage(HdRetainedTypedSampledDataSource<UsdStageRefPtr>::New(stage))
            .SetAddDrawModeSceneIndex(HdRetainedTypedSampledDataSource<bool>::New(true))
            .Build()));
    // Hydra itself would start at frame 0.
    show_frame(stage->GetStartTimeCode());
}

double Scene::meters_per_unit() const { return UsdGeomGetStageMetersPerUnit(stage_); }

rust::String Scene::up_axis() const { return Text(UsdGeomGetStageUpAxis(stage_).GetString()); }

rust::Vec<Problem> Scene::problems() const {
    rust::Vec<Problem> out;
    for (const PcpErrorBasePtr &error : stage_->GetCompositionErrors()) {
        out.push_back({Text(error->rootSite.path.GetString()), Text(error->ToString())});
    }
    return out;
}

void Scene::show_frame(double frame) const { hydra_->SetTime(UsdTimeCode(frame)); }

rust::Vec<Prim> Scene::prims() const {
    return OrThrow([&] {
        rust::Vec<Prim> out;
        for (const SdfPath &path : HdSceneIndexPrimView(hydra_)) {
            out.push_back(Describe(*hydra_, path));
        }
        return out;
    });
}

Mesh Scene::mesh(rust::Str path) const {
    return OrThrow([&] {
        const auto data = DataAt(*hydra_, PathOf(path));
        const auto mesh = HdMeshSchema::GetFromParent(data);
        const auto topology = mesh.GetTopology();
        Mesh out{};
        out.counts = Ints(ValueOr(topology.GetFaceVertexCounts(), VtIntArray()));
        out.corners = Ints(ValueOr(topology.GetFaceVertexIndices(), VtIntArray()));
        out.holes = Ints(ValueOr(topology.GetHoleIndices(), VtIntArray()));
        out.left_handed = ValueOr(topology.GetOrientation(), HdTokens->rightHanded) == HdTokens->leftHanded;
        out.smoothing = Text(ValueOr(mesh.GetSubdivisionScheme(), TfToken("none")).GetString());
        out.points_are_computed =
            HdExtComputationPrimvarsSchema::GetFromParent(data).GetExtComputationPrimvar(HdTokens->points).IsDefined();
        return out;
    });
}

Solid Scene::solid(rust::Str path) const {
    return OrThrow([&] {
        const auto data = DataAt(*hydra_, PathOf(path));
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

Values Scene::triples(rust::Str path, rust::Str name) const {
    return OrThrow([&] {
        Values out{};
        out.numbers = Floats(Primvar<GfVec3f>(*hydra_, path, name, out));
        return out;
    });
}

Values Scene::singles(rust::Str path, rust::Str name) const {
    return OrThrow([&] {
        Values out{};
        const VtFloatArray values = Primvar<float>(*hydra_, path, name, out);
        out.numbers = floats({values.cdata(), values.size()});
        return out;
    });
}

Copies Scene::copies(rust::Str instancer) const {
    return OrThrow([&] {
        const auto data = DataAt(*hydra_, PathOf(instancer));
        const auto topology = HdInstancerTopologySchema::GetFromParent(data);
        Copies out{};
        out.prototypes = Words(topology.GetPrototypes());
        out.locations = Words(topology.GetInstanceLocations());
        for (const bool shown : ValueOr(topology.GetMask(), VtBoolArray())) {
            out.shown.push_back(shown);
        }
        const auto primvars = HdPrimvarsSchema::GetFromParent(data);
        const auto value = [&](const TfToken &name) {
            const auto source = primvars.GetPrimvar(name).GetPrimvarValue();
            return source ? source->GetValue(0.0f) : VtValue();
        };
        out.translations = Floats(value(HdInstancerTokens->instanceTranslations).GetWithDefault(VtVec3fArray()));
        out.scales = Floats(value(HdInstancerTokens->instanceScales).GetWithDefault(VtVec3fArray()));
        const auto turn = [&](const auto &rotations) {
            VtVec4fArray parts;
            parts.reserve(rotations.size());
            for (const auto &rotation : rotations) {
                const GfVec3f axis(rotation.GetImaginary());
                parts.emplace_back(axis[0], axis[1], axis[2], float(rotation.GetReal()));
            }
            return Floats(parts);
        };
        const VtValue rotations = value(HdInstancerTokens->instanceRotations);
        out.rotations = rotations.IsHolding<VtQuathArray>() ? turn(rotations.UncheckedGet<VtQuathArray>())
                                                            : turn(rotations.GetWithDefault(VtQuatfArray()));
        const auto matrices = value(HdInstancerTokens->instanceTransforms).GetWithDefault(VtMatrix4dArray());
        if (!matrices.empty()) {
            out.matrices = doubles({matrices.cdata()->data(), matrices.size() * 16});
        }
        return out;
    });
}

rust::Vec<int32_t> Scene::copies_of(rust::Str instancer, rust::Str prototype) const {
    return OrThrow([&] {
        const auto data = DataAt(*hydra_, PathOf(instancer));
        return Ints(HdInstancerTopologySchema::GetFromParent(data).ComputeInstanceIndicesForProto(PathOf(prototype)));
    });
}

Light Scene::light(rust::Str path) const {
    return OrThrow([&] {
        const auto data = DataAt(*hydra_, PathOf(path));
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
        const auto file = [&](const TfToken &name) {
            return Text(Named(light, name, SdfAssetPath()).GetAssetPath());
        };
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
        out.texture = file(HdLightTokens->textureFile);
        out.ies_profile = file(HdLightTokens->shapingIesFile);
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

Camera Scene::camera(rust::Str path) const {
    return OrThrow([&] {
        const auto camera = HdCameraSchema::GetFromParent(DataAt(*hydra_, PathOf(path)));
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
        out.shutter = ValueOr(camera.GetShutterClose(), 0.0) - ValueOr(camera.GetShutterOpen(), 0.0);
        out.clipping_planes = ValueOr(camera.GetClippingPlanes(), VtArray<GfVec4d>()).size();
        out.lens_distortion = Text(ValueOr(camera.GetLensDistortion().GetType(), TfToken()).GetString());
        return out;
    });
}

RenderSettings Scene::render_settings() const {
    return OrThrow([&] {
        RenderSettings out{};
        const SdfPath path =
            ValueOr(HdSceneGlobalsSchema::GetFromSceneIndex(hydra_).GetActiveRenderSettingsPrim(), SdfPath());
        if (path.IsEmpty()) {
            return out;
        }
        const auto settings = UsdImagingUsdRenderSettingsSchema::GetFromParent(DataAt(*hydra_, path));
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

std::unique_ptr<Scene> open(rust::Str path) {
    return OrThrow([&] {
        const UsdStageRefPtr stage = UsdStage::Open(std::string(path));
        // Without a stage OpenUSD has posted an error, which becomes an exception on the way out.
        return stage ? std::make_unique<Scene>(stage) : nullptr;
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

} // namespace n3::hydra
