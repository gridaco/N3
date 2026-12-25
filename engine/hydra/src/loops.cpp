#include "n3-hydra/src/loops.h"

#include <algorithm>
#include <unordered_map>
#include <utility>
#include <vector>

#include <pxr/usd/usdShade/connectableAPI.h>
#include <pxr/usd/usdShade/material.h>
#include <pxr/usd/usdShade/nodeGraph.h>
#include <pxr/usd/usdShade/shader.h>

#include "n3-hydra/src/around.h"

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
        const UsdPrim prim = stage_->GetPrimAtPath(path);
        // Something else may have taken it away since then.
        if (!prim || (!prim.IsA<UsdShadeShader>() && !prim.IsA<UsdShadeNodeGraph>())) {
            continue;
        }
        for (const UsdShadeMaterial &material : MaterialsAround(prim)) {
            if (seen.insert(material.GetPath()).second && HasLoop(material)) {
                return true;
            }
        }
    }
    return false;
}

} // namespace n3::hydra
