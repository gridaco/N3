#include "n3-hydra/src/around.h"

#include <set>

using namespace pxr;

namespace n3::hydra {

std::vector<UsdShadeMaterial> MaterialsAround(const UsdPrim &start) {
    std::vector<UsdShadeMaterial> out;
    std::vector<UsdPrim> starts = {start};
    std::set<SdfPath> seen;
    while (!starts.empty()) {
        UsdPrim prim = starts.back();
        starts.pop_back();
        while (prim && seen.insert(prim.GetPath()).second) {
            if (const UsdShadeMaterial material{prim}) {
                out.push_back(material);
                break;
            }
            if (prim.IsPrototype()) {
                const std::vector<UsdPrim> instances = prim.GetInstances();
                starts.insert(starts.end(), instances.begin(), instances.end());
            }
            prim = prim.GetParent();
        }
    }
    return out;
}

} // namespace n3::hydra
