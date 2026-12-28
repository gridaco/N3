// Read from the composed stage. The imaging scene index can flatten instances, change names
// and leave out entire subtrees, such as the networks inside a material.
#include "n3-hydra/src/stage.h"

#include <pxr/usd/usd/primFlags.h>
#include <pxr/usd/usdGeom/camera.h>
#include <pxr/usd/usdGeom/imageable.h>
#include <pxr/usd/usdLux/lightAPI.h>
#include <pxr/usd/usdShade/materialBindingAPI.h>

#include "n3-hydra/src/ask.h"
#include "n3-hydra/src/bridge.rs.h"

using namespace pxr;

namespace n3::hydra {

static auto Children(const UsdPrim &prim) {
    return prim.GetFilteredChildren(UsdTraverseInstanceProxies(UsdPrimAllPrimsPredicate));
}

static PrimInfo About(const UsdPrim &prim) {
    const auto children = Children(prim);
    return {Text(prim.GetPath()), Text(prim.GetTypeName().GetString()), prim.IsActive(),
            children.begin() != children.end(), prim.IsInstance(), prim.IsInstanceProxy()};
}

rust::Vec<PrimInfo> Stage::children(rust::Str path) const {
    return OrThrow([&] {
        rust::Vec<PrimInfo> result;
        for (const auto &child : Children(something(path))) {
            result.push_back(About(child));
        }
        return result;
    });
}

static const char *Source(const UsdResolveInfo &info) {
    switch (info.GetSource()) {
    case UsdResolveInfoSourceDefault: return "authored";
    case UsdResolveInfoSourceTimeSamples: return "time samples";
    case UsdResolveInfoSourceValueClips: return "value clips";
    case UsdResolveInfoSourceSpline: return "spline";
    case UsdResolveInfoSourceFallback: return "schema fallback";
    default: return info.ValueIsBlocked() ? "blocked" : "no value";
    }
}

// Keep inspection of a collection bounded even when it targets an entire scene.
static rust::String Targets(const SdfPathVector &paths) {
    if (paths.empty()) {
        return Text(std::string("—"));
    }
    const auto &first = paths.front().GetString();
    if (paths.size() == 1) {
        return Text(first);
    }
    return Text(first + " and " + std::to_string(paths.size() - 1) + " more");
}

static Property Describe(const UsdAttribute &attribute, UsdTimeCode time) {
    const auto type = attribute.GetTypeName();
    SdfPathVector connections;
    if (attribute.GetConnections(&connections) && !connections.empty()) {
        return {Text(attribute.GetName().GetString()), Text(type.GetAsToken().GetString()),
                Targets(connections), Text(std::string("connection"))};
    }
    VtValue value;
    const auto info = attribute.GetResolveInfo(time);
    // Asking for even one item of a time-sampled array can load and interpolate millions.
    std::string shown;
    if (type.IsArray()) {
        shown = info.GetSource() == UsdResolveInfoSourceNone ? "—" : "Array";
    } else if (attribute.Get(&value, time)) {
        shown = TfStringify(value);
    } else {
        shown = "—";
    }
    return {Text(attribute.GetName().GetString()), Text(type.GetAsToken().GetString()),
            Text(shown), Text(std::string(Source(info)))};
}

Inspection Stage::inspect(rust::Str path) const {
    return OrThrow([&] {
        const auto prim = something(path);
        if (prim.IsPseudoRoot()) {
            throw std::runtime_error("choose a prim below the root");
        }
        Inspection result;
        result.prim = About(prim);
        if (const UsdGeomImageable imageable{prim}) {
            result.visibility = Text(imageable.ComputeVisibility(frame_).GetString());
        }
        UsdRelationship binding;
        const auto material = UsdShadeMaterialBindingAPI(prim).ComputeBoundMaterial(
            UsdShadeTokens->allPurpose, &binding);
        if (material) {
            result.material = Text(material.GetPath());
        }
        if (binding) {
            result.binding = Text(binding.GetPath());
        }

        const bool defaults = prim.IsA<UsdGeomCamera>() || prim.HasAPI<UsdLuxLightAPI>();
        for (const auto &attribute : prim.GetAttributes()) {
            if (attribute.IsAuthored() || (defaults && attribute.HasFallbackValue())) {
                result.properties.push_back(Describe(attribute, frame_));
            }
        }
        for (const auto &rel : prim.GetAuthoredRelationships()) {
            SdfPathVector paths;
            rel.GetTargets(&paths);
            result.properties.push_back({Text(rel.GetName().GetString()), Text(std::string("rel")),
                                         Targets(paths), Text(std::string("relationship"))});
        }
        return result;
    });
}

} // namespace n3::hydra
