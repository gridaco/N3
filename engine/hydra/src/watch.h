// Notes what changes in a Hydra scene, until somebody asks.
#pragma once

#include <pxr/imaging/hd/sceneIndex.h>
#include <pxr/imaging/hd/sceneIndexObserver.h>
#include <pxr/usd/sdf/pathTable.h>

namespace n3::hydra {

// Written by cxx from bridge.rs.
struct Changes;

class Watch : public pxr::HdSceneIndexObserver {
  public:
    explicit Watch(const pxr::HdSceneIndexBaseRefPtr &scene);
    ~Watch() override;

    Changes changes();

    void PrimsAdded(const pxr::HdSceneIndexBase &sender, const AddedPrimEntries &entries) override;
    void PrimsRemoved(const pxr::HdSceneIndexBase &sender, const RemovedPrimEntries &entries) override;
    void PrimsDirtied(const pxr::HdSceneIndexBase &sender, const DirtiedPrimEntries &entries) override;
    void PrimsRenamed(const pxr::HdSceneIndexBase &sender, const RenamedPrimEntries &entries) override;

  private:
    void everything(Changes &out);
    void since_last_time(Changes &out);
    void look_for_collections(const pxr::SdfPath &path);
    void forget_collections(const pxr::SdfPath &path);

    pxr::HdSceneIndexBaseRefPtr scene_;
    // Until somebody asks for the first time, everything is new and nothing needs a note.
    bool asked_ = false;
    pxr::SdfPathVector gone_;
    // A bit for each question in `Topics` of bridge.rs, and one for what is new.
    pxr::SdfPathTable<unsigned> changed_;
    // Whether something has collections that can give others a material.
    pxr::SdfPathTable<bool> collects_;
    // Something else decides now which materials things have.
    bool rebound_ = false;
};

} // namespace n3::hydra
