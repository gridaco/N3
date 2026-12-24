#include "n3-hydra/src/files.h"

#include <stdexcept>
#include <string>

#include <pxr/usd/ar/resolvedPath.h>
#include <pxr/usd/ar/resolver.h>
#include <pxr/usd/sdf/layer.h>
#include <pxr/usd/usdMtlx/utils.h>
#include <pxr/usd/usdShade/udimUtils.h>

#include "n3-hydra/src/ask.h"
#include "n3-hydra/src/bridge.rs.h"

using namespace pxr;

namespace n3::hydra {

File::File(const std::shared_ptr<ArAsset> &asset) : asset_(asset), buffer_(asset->GetBuffer()) {
    if (!buffer_) {
        throw std::runtime_error("it cannot be read");
    }
}

rust::Slice<const uint8_t> File::bytes() const {
    return {reinterpret_cast<const uint8_t *>(buffer_.get()), asset_->GetSize()};
}

std::unique_ptr<File> open_file(rust::Str path) {
    return OrThrow([&] {
        const auto asset = ArGetResolver().OpenAsset(ArResolvedPath(std::string(path)));
        if (!asset) {
            throw std::runtime_error("it cannot be opened");
        }
        return std::make_unique<File>(asset);
    });
}

rust::Vec<Tile> tiles(rust::Str path) {
    return OrThrow([&] {
        rust::Vec<Tile> out;
        // The path does not depend on a layer any more.
        for (const auto &[file, number] : UsdShadeUdimUtils::ResolveUdimTilePaths(std::string(path), SdfLayerHandle())) {
            out.push_back({Text(file), Text(number)});
        }
        return out;
    });
}

rust::Vec<rust::String> materialx_folders() {
    return OrThrow([&] {
        rust::Vec<rust::String> out;
        for (const std::string &folder : UsdMtlxSearchPaths()) {
            out.push_back(Text(folder));
        }
        return out;
    });
}

} // namespace n3::hydra
