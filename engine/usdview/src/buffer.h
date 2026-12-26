// A part of a picture in ordinary memory, where every host can get it.
#pragma once

#include <atomic>
#include <cstdint>
#include <vector>

#include <pxr/imaging/hd/renderBuffer.h>

#include "rust/cxx.h"

namespace n3::usdview {

class Buffer final : public pxr::HdRenderBuffer {
  public:
    explicit Buffer(const pxr::SdfPath &path) : HdRenderBuffer(path) {}

    bool Allocate(const pxr::GfVec3i &size, pxr::HdFormat format, bool is_multisampled) override;
    unsigned GetWidth() const override { return width_; }
    unsigned GetHeight() const override { return height_; }
    unsigned GetDepth() const override { return 1; }
    pxr::HdFormat GetFormat() const override { return format_; }
    bool IsMultiSampled() const override { return false; }

    void *Map() override;
    void Unmap() override { --readers_; }
    bool IsMapped() const override { return readers_ > 0; }
    void Resolve() override {}
    bool IsConverged() const override { return is_finished_; }

    void set_finished(bool is_finished) { is_finished_ = is_finished; }
    // Whether it has no picture.
    bool is_empty() const { return is_empty_; }
    // For a picture.
    rust::Slice<uint8_t> bytes();
    // Shows this instead of a picture.
    void fill(const pxr::VtValue &color);

  protected:
    void _Deallocate() override;

  private:
    unsigned width_ = 0;
    unsigned height_ = 0;
    pxr::HdFormat format_ = pxr::HdFormatInvalid;
    std::vector<uint8_t> bytes_;
    bool is_empty_ = true;
    std::atomic<int> readers_ = 0;
    std::atomic<bool> is_finished_ = false;
};

} // namespace n3::usdview
