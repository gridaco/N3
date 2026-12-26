#include "n3-usdview/src/buffer.h"

#include <cstring>

#include <pxr/base/gf/vec4f.h>
#include <pxr/base/gf/vec4h.h>

using namespace pxr;

namespace n3::usdview {

bool Buffer::Allocate(const GfVec3i &size, HdFormat format, bool) {
    _Deallocate();
    if (size[0] < 0 || size[1] < 0 || size[2] != 1) {
        TF_WARN("N3 only draws flat pictures.");
        return false;
    }
    width_ = size[0];
    height_ = size[1];
    format_ = format;
    bytes_.resize(size_t(width_) * height_ * HdDataSizeOfFormat(format));
    return true;
}

void Buffer::_Deallocate() {
    TF_VERIFY(!IsMapped());
    width_ = height_ = 0;
    format_ = HdFormatInvalid;
    bytes_.clear();
    is_empty_ = true;
    is_finished_ = false;
}

void *Buffer::Map() {
    ++readers_;
    return bytes_.data();
}

rust::Slice<uint8_t> Buffer::bytes() {
    is_empty_ = false;
    return {bytes_.data(), bytes_.size()};
}

void Buffer::fill(const VtValue &color) {
    if (!is_empty_) {
        return;
    }
    const auto repeat = [&](const auto &pixel) {
        for (size_t at = 0; at + sizeof(pixel) <= bytes_.size(); at += sizeof(pixel)) {
            std::memcpy(&bytes_[at], &pixel, sizeof(pixel));
        }
    };
    if (format_ == HdFormatFloat16Vec4 && color.IsHolding<GfVec4f>()) {
        repeat(GfVec4h(color.UncheckedGet<GfVec4f>()));
    } else if (format_ == HdFormatFloat32) {
        repeat(color.GetWithDefault<float>(1.0f));
    }
}

} // namespace n3::usdview
