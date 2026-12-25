// A few rules of USD that OpenUSD forgets when it makes a Hydra scene, put right at the very
// beginning, before its own steps build on them.
#pragma once

#include <pxr/imaging/hd/filteringSceneIndex.h>

namespace n3::hydra {

class Completed : public pxr::HdSingleInputFilteringSceneIndexBase {
  public:
    explicit Completed(const pxr::HdSceneIndexBaseRefPtr &scene);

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
    pxr::HdDataSourceLocatorSet handed_down(const pxr::SdfPath &path,
                                            const pxr::HdDataSourceLocatorSet &changed) const;
};

} // namespace n3::hydra
