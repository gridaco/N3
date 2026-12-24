// Smooth surfaces, worked out by the OpenSubdiv that OpenUSD brings along.
#pragma once

#include "rust/cxx.h"

namespace n3::hydra {

// Written by cxx from bridge.rs.
struct Cage;
struct Finer;

// Cuts the smooth surface that a cage stands for into triangles, whose corners all lie on it.
//
// OpenSubdiv trusts what it is given, so `smooth.rs` makes sure that all lists fit each
// other. What OpenSubdiv has against a cage becomes an exception.
Finer smooth(const Cage &cage);

} // namespace n3::hydra
