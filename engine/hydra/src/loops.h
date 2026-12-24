// Finds materials that OpenUSD cannot follow.
#pragma once

#include <set>

#include <pxr/base/tf/notice.h>
#include <pxr/usd/usd/notice.h>
#include <pxr/usd/usd/stage.h>

namespace n3::hydra {

// When something about a material changes, OpenUSD 26.11 follows its links to find out what that
// means. If they lead in a circle, it never comes back and the program ends. This notices such
// materials before OpenUSD gets to them.
class Loops : public pxr::TfWeakBase {
  public:
    explicit Loops(const pxr::UsdStageRefPtr &stage);
    ~Loops();

    // Whether one of the materials that changed since the last time has such links.
    bool is_in_the_way();

  private:
    void note(const pxr::UsdNotice::ObjectsChanged &notice);

    pxr::UsdStageRefPtr stage_;
    pxr::TfNotice::Key key_;
    // The prims whose properties changed.
    std::set<pxr::SdfPath> changed_;
};

} // namespace n3::hydra
