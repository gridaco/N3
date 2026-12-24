// Puts right what OpenUSD 26.11 says about a scene.
#pragma once

#include <set>

#include <pxr/base/tf/notice.h>
#include <pxr/imaging/hd/filteringSceneIndex.h>
#include <pxr/usd/usd/notice.h>
#include <pxr/usd/usd/stage.h>

namespace n3::hydra {

// Goes right behind the part of OpenUSD that turns a file into a scene, where things still have
// the paths that they have in the file. Three things are wrong there:
//
// - It keeps the list of faces of a part of a mesh open in the file from when it first looked. When
//   another layer has a list of its own later, nobody hears of it. And it does not say in which
//   schema the lists are when they change. Behind this, every question gets a new answer, and what
//   changes has its full name.
// - It moves the color space of a `UsdUVTexture` over to the texture's file, and forgets it when the
//   file is named elsewhere, such as in an input of the material. Behind this, the color space is
//   also where the file has it.
// - It says nothing when a material loses an output, and may go on showing what was connected to it.
//   This tells about it.
class Mended : public pxr::HdSingleInputFilteringSceneIndexBase {
  public:
    Mended(const pxr::HdSceneIndexBaseRefPtr &scene, const pxr::UsdStageRefPtr &stage);
    ~Mended() override;

    // Tells what OpenUSD left out about the changes that it has just told.
    void say_the_rest();

    pxr::HdSceneIndexPrim GetPrim(const pxr::SdfPath &path) const override;
    pxr::SdfPathVector GetChildPrimPaths(const pxr::SdfPath &path) const override;

  protected:
    using Observer = pxr::HdSceneIndexObserver;

    void _PrimsAdded(const pxr::HdSceneIndexBase &, const Observer::AddedPrimEntries &entries) override;
    void _PrimsRemoved(const pxr::HdSceneIndexBase &, const Observer::RemovedPrimEntries &entries) override;
    void _PrimsDirtied(const pxr::HdSceneIndexBase &, const Observer::DirtiedPrimEntries &entries) override;

  private:
    void note(const pxr::UsdNotice::ObjectsChanged &notice);

    pxr::UsdStageRefPtr stage_;
    pxr::TfNotice::Key key_;
    // Those that have come or gone, of all things that have any.
    std::set<pxr::SdfPath> outputs_;
};

} // namespace n3::hydra
