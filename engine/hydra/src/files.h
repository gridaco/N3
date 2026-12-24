// Files that a scene names besides its layers, such as pictures.
#pragma once

#include <memory>

#include <pxr/usd/ar/asset.h>

#include "rust/cxx.h"

namespace n3::hydra {

// Written by cxx from bridge.rs.
struct Tile;

class File {
  public:
    explicit File(const std::shared_ptr<pxr::ArAsset> &asset);

    rust::Slice<const uint8_t> bytes() const;

  private:
    // Some files are already in memory, and some are read right now.
    std::shared_ptr<pxr::ArAsset> asset_;
    std::shared_ptr<const char> buffer_;
};

std::unique_ptr<File> open_file(rust::Str path);
rust::Vec<Tile> tiles(rust::Str path);
rust::Vec<rust::String> materialx_folders();

} // namespace n3::hydra
