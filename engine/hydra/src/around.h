// Which materials something is a part of.
#pragma once

#include <vector>

#include <pxr/usd/usd/prim.h>
#include <pxr/usd/usdShade/material.h>

namespace n3::hydra {

// The nearest one, going up. What is in a prototype is a part of all its instances, so there can be
// many. A material is a part of itself.
std::vector<pxr::UsdShadeMaterial> MaterialsAround(const pxr::UsdPrim &prim);

} // namespace n3::hydra
