// Finds out what is wrong with the bones and the blend shapes that move something.
#pragma once

#include <set>
#include <string>
#include <vector>

#include <pxr/imaging/hd/sceneIndex.h>
#include <pxr/usd/sdf/path.h>

namespace n3::hydra {

// What is said here does not fit together, or cannot be shown yet. OpenUSD prints a line about it at best, and
// then shows something else than the file wants.
using Wrong = std::vector<std::string>;

struct WhatMoves {
    Wrong wrong;
    // The animations, which have to be asked for each frame.
    std::set<pxr::SdfPath> animations;
};

// What moves a mesh or a solid.
WhatMoves BonesOf(const pxr::HdSceneIndexBase &scene, const pxr::SdfPath &path);

Wrong WrongAboutAnimation(const pxr::HdSceneIndexBase &scene, const pxr::SdfPath &path);

} // namespace n3::hydra
