// A few rules of USD that OpenUSD forgets when it makes a Hydra scene, put right at the very
// beginning, before its own steps build on them.
#pragma once

#include <pxr/imaging/hd/filteringSceneIndex.h>
#include <pxr/usd/usd/stage.h>
#include <pxr/usd/usd/timeCode.h>

namespace n3::hydra {

class Completed : public pxr::HdSingleInputFilteringSceneIndexBase {
  public:
    Completed(const pxr::HdSceneIndexBaseRefPtr &scene, const pxr::UsdStageRefPtr &stage);

    // What the scene shows from now on. Has to be known here before the scene itself is told.
    void set_frame(pxr::UsdTimeCode frame) { frame_ = frame; }

    // The prototypes of an instancer, or the copies of each, when OpenUSD must not be asked.
    pxr::HdDataSourceBaseHandle own_lists(const pxr::SdfPath &path, const pxr::TfToken &name) const;

    pxr::HdSceneIndexPrim GetPrim(const pxr::SdfPath &path) const override;
    pxr::SdfPathVector GetChildPrimPaths(const pxr::SdfPath &path) const override;

  protected:
    void _PrimsAdded(const pxr::HdSceneIndexBase &sender,
                     const pxr::HdSceneIndexObserver::AddedPrimEntries &entries) override;
    void _PrimsRemoved(const pxr::HdSceneIndexBase &sender,
                       const pxr::HdSceneIndexObserver::RemovedPrimEntries &entries) override;
    void _PrimsDirtied(const pxr::HdSceneIndexBase &sender,
                       const pxr::HdSceneIndexObserver::DirtiedPrimEntries &entries) override;

  private:
    pxr::HdContainerDataSourceHandle with_own_lists(const pxr::SdfPath &path,
                                                    const pxr::HdContainerDataSourceHandle &instancer) const;
    bool switches_copies_off(const pxr::SdfPath &path) const;
    pxr::HdDataSourceLocatorSet handed_down(const pxr::SdfPath &path,
                                            const pxr::HdDataSourceLocatorSet &changed) const;

    pxr::UsdStageRefPtr stage_;
    pxr::UsdTimeCode frame_;
};

} // namespace n3::hydra
