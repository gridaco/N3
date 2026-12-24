#include "n3-hydra/src/loops.h"

#include <algorithm>
#include <unordered_map>
#include <utility>
#include <vector>

#include <pxr/usd/usdShade/connectableAPI.h>
#include <pxr/usd/usdShade/material.h>
#include <pxr/usd/usdShade/nodeGraph.h>
#include <pxr/usd/usdShade/shader.h>

using namespace pxr;

namespace n3::hydra {
namespace {

using Link = UsdShadeConnectionSourceInfo;

// Goes the same way as OpenUSD, which looks at everything that goes into a node, also when only
// some of it matters for the output in question.
class Walk {
  public:
    explicit Walk(const UsdShadeMaterial &material) : material_(material.GetPrim()) {}

    bool comes_back(const UsdShadeSourceInfoVector &links) {
        return std::any_of(links.begin(), links.end(), [&](const Link &link) { return comes_back(link); });
    }

  private:
    bool comes_back(const Link &link) {
        const auto [known, is_first] = being_followed_.try_emplace(link, true);
        if (!is_first) {
            return known->second;
        }
        if (link.IsValid() && link.source.GetPrim() != material_) {
            if (link.sourceType == UsdShadeAttributeType::Output) {
                const UsdShadeOutput output = link.source.GetOutput(link.sourceName);
                if (output && comes_back(output.GetConnectedSources())) {
                    return true;
                }
            }
            for (const UsdShadeInput &input : link.source.GetInputs()) {
                if (comes_back(input.GetConnectedSources())) {
                    return true;
                }
            }
        }
        being_followed_[link] = false;
        return false;
    }

    UsdPrim material_;
    // All links that were seen. The way back from the others is known.
    std::unordered_map<Link, bool, TfHash> being_followed_;
};

bool HasLoop(const UsdShadeMaterial &material) {
    Walk walk(material);
    const std::vector<UsdShadeOutput> outputs = material.GetOutputs();
    return std::any_of(outputs.begin(), outputs.end(),
                       [&](const UsdShadeOutput &output) { return walk.comes_back(output.GetConnectedSources()); });
}

} // namespace

Loops::Loops(const UsdStageRefPtr &stage) : stage_(stage) {
    key_ = TfNotice::Register(TfCreateWeakPtr(this), &Loops::note, UsdStagePtr(stage));
}

Loops::~Loops() { TfNotice::Revoke(key_); }

void Loops::note(const UsdNotice::ObjectsChanged &notice) {
    // Where more than properties changed, OpenUSD starts again anyway.
    for (const auto &paths : {notice.GetResyncedPaths(), notice.GetChangedInfoOnlyPaths()}) {
        for (const SdfPath &path : paths) {
            if (path.IsPropertyPath()) {
                changed_.insert(path.GetPrimPath());
            }
        }
    }
}

bool Loops::is_in_the_way() {
    std::set<SdfPath> seen;
    for (const SdfPath &path : std::exchange(changed_, {})) {
        std::vector<UsdPrim> starts = {stage_->GetPrimAtPath(path)};
        // Something else may have taken it away since then.
        if (!starts[0] || (!starts[0].IsA<UsdShadeShader>() && !starts[0].IsA<UsdShadeNodeGraph>())) {
            continue;
        }
        while (!starts.empty()) {
            UsdPrim prim = starts.back();
            starts.pop_back();
            // Up to the material that it is a part of.
            while (prim && seen.insert(prim.GetPath()).second) {
                if (const UsdShadeMaterial material{prim}) {
                    if (HasLoop(material)) {
                        return true;
                    }
                    break;
                }
                if (prim.IsPrototype()) {
                    const std::vector<UsdPrim> instances = prim.GetInstances();
                    starts.insert(starts.end(), instances.begin(), instances.end());
                }
                prim = prim.GetParent();
            }
        }
    }
    return false;
}

} // namespace n3::hydra
