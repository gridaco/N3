// Puts right what OpenUSD 26.11 says about a scene.
#pragma once

#include <mutex>
#include <optional>
#include <set>

#include <pxr/base/tf/notice.h>
#include <pxr/imaging/hd/filteringSceneIndex.h>
#include <pxr/usd/usd/notice.h>
#include <pxr/usd/usd/stage.h>

namespace n3::hydra {

// Goes right behind the part of OpenUSD that turns a file into a scene, where things still have
// the paths that they have in the file. These things are wrong there:
//
// - It keeps the list of faces of a part of a mesh open in the file from when it first looked. When
//   another layer has a list of its own later, nobody hears of it. Nor does it say that such lists
//   are animated. Behind this, every question gets a new answer.
// - It moves the color space of a `UsdUVTexture` over to the texture's file, and forgets it when the
//   file is named elsewhere, such as in an input of the material. Behind this, the color space is
//   also where the file has it.
// - It keeps what it has said about the nodes of a material, and mostly forgets the wrong ones when
//   something changes. It is only right when a shader directly below the material gets other values.
//   After everything else, such as an output or a node that is gone, or a value in a node graph, this
//   has the whole material read again.
// - It says nothing when something hands down another color space than before. This tells everybody
//   below.
// - It trusts that an animation has as many weights as blend shapes. If there are more, it reads what
//   lies behind the names, and crashes. This gives them empty names, which no mesh knows.
// - It makes a list that is as long as the largest number of a point that a blend shape moves. A wrong
//   one can take all memory. This leaves out those that no mesh has.
// - It does not see which bones hold a mesh when the file has a list of indices for that. It does not
//   see such normals either, nor any with another precision, and throws them away. This spreads them
//   out.
// - It tells a mesh about another pose, but not that something else is different about its bones or its
//   blend shapes. It takes no notice either when a mesh gets some later. After such a change, this has
//   everything read again that they move.
class Mended : public pxr::HdSingleInputFilteringSceneIndexBase {
  public:
    Mended(const pxr::HdSceneIndexBaseRefPtr &scene, const pxr::UsdStageRefPtr &stage);
    ~Mended() override;

    // Tells what OpenUSD left out about the changes that it has just told.
    void say_the_rest();
    // The same for another frame.
    void say_the_rest_of_a_frame();

    // Somebody looks at the faces of a part. Like OpenUSD, this only tells what somebody has seen.
    void looks_at_part(const pxr::SdfPath &path) const;

    // How many points the largest mesh has that blend shapes move.
    size_t most_points() const;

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
    // Things that have come or gone, or something about them has.
    std::set<pxr::SdfPath> come_or_gone_;
    // Things of which only values have changed.
    std::set<pxr::SdfPath> changed_;
    // Things that hand down another color space.
    std::set<pxr::SdfPath> recolored_;
    // Things of which something else is known about their bones or blend shapes.
    std::set<pxr::SdfPath> rebound_;
    // Parts with other faces in another frame. OpenUSD asks from several threads.
    mutable std::set<pxr::SdfPath> animated_parts_;
    // It takes a while to find out, so nobody does before somebody wants to know.
    mutable std::optional<size_t> most_points_;
    mutable std::mutex lock_;
};

} // namespace n3::hydra
