// How the C++ part talks: to OpenUSD, and to Rust.
#pragma once

#include <algorithm>
#include <array>
#include <set>
#include <stdexcept>
#include <string>

#include <pxr/base/gf/matrix4d.h>
#include <pxr/base/tf/errorMark.h>
#include <pxr/base/tf/stringUtils.h>
#include <pxr/usd/sdf/path.h>

#include "rust/cxx.h"

namespace n3::hydra {

inline rust::String Text(const std::string &text) {
    // File names can hold bytes that are not UTF-8, which Rust refuses.
    return rust::String::lossy(text);
}

inline rust::String Text(const pxr::SdfPath &path) { return Text(path.GetString()); }

inline pxr::SdfPath PathOf(rust::Str path) { return pxr::SdfPath(std::string(path)); }

// Matrices cross the border as USD writes them.
inline std::array<double, 16> Rows(const pxr::GfMatrix4d &matrix) {
    std::array<double, 16> rows;
    std::copy_n(matrix.data(), 16, rows.begin());
    return rows;
}

// What OpenUSD has complained about since the mark was set. Empty when all went well.
inline std::string Complaints(pxr::TfErrorMark &errors) {
    std::set<std::string> said; // often the same thing several times
    std::string text;
    for (const pxr::TfError &error : errors) {
        const std::string words = pxr::TfStringTrimRight(error.GetCommentary(), ".");
        if (said.insert(words).second) {
            text += (text.empty() ? "" : "; ") + words;
        }
    }
    errors.Clear();
    return text;
}

// Runs something that asks OpenUSD, and turns complaints into an exception.
template <class Ask> auto OrThrow(Ask ask) {
    pxr::TfErrorMark errors;
    auto answer = ask();
    if (!errors.IsClean()) {
        throw std::runtime_error(Complaints(errors));
    }
    return answer;
}

} // namespace n3::hydra
