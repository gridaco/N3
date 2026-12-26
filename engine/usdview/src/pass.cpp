#include "n3-usdview/src/pass.h"

#include <algorithm>

#include <pxr/imaging/hd/camera.h>
#include <pxr/imaging/hd/renderIndex.h>
#include <pxr/imaging/hd/renderPassState.h>
#include <pxr/imaging/hd/tokens.h>

#include "n3-usdview/src/bridge.rs.h"
#include "n3-usdview/src/buffer.h"

using namespace pxr;

namespace n3::usdview {
namespace {

std::array<double, 16> Rows(const GfMatrix4d &matrix) {
    std::array<double, 16> out;
    std::copy_n(matrix.data(), out.size(), out.begin());
    return out;
}

// A buffer that the host wants to be filled, and what it wants to see where nothing is.
struct Wanted {
    Buffer *buffer = nullptr;
    VtValue nothing;
};

} // namespace

void Pass::_Execute(const HdRenderPassStateSharedPtr &state, const TfTokenVector &purposes) {
    Wanted colors;
    Wanted depths;
    for (const HdRenderPassAovBinding &binding : state->GetAovBindings()) {
        HdBprim *found = binding.renderBuffer;
        if (!found) {
            found = GetRenderIndex()->GetBprim(HdPrimTypeTokens->renderBuffer, binding.renderBufferId);
        }
        auto *const buffer = static_cast<Buffer *>(found);
        if (!buffer) {
            continue;
        }
        if (binding.aovName == HdAovTokens->color && buffer->GetFormat() == HdFormatFloat16Vec4) {
            colors = {buffer, binding.clearValue};
        } else if (binding.aovName == HdAovTokens->depth && buffer->GetFormat() == HdFormatFloat32) {
            depths = {buffer, binding.clearValue};
        } else {
            TF_WARN("N3 does not draw `%s` in this format.", binding.aovName.GetText());
            buffer->fill(binding.clearValue);
        }
    }
    const Buffer *const any = colors.buffer ? colors.buffer : depths.buffer;
    if (!any) {
        return;
    }

    const auto shows = [&](const TfToken &purpose) {
        return std::find(purposes.begin(), purposes.end(), purpose) != purposes.end();
    };
    const GfVec4f background = colors.nothing.GetWithDefault<GfVec4f>(GfVec4f(0.0f));
    View view;
    view.to_camera = Rows(state->GetWorldToViewMatrix());
    view.to_picture = Rows(state->GetProjectionMatrix());
    view.camera = state->GetCamera() ? state->GetCamera()->GetId().GetString() : std::string();
    view.width = any->GetWidth();
    view.height = any->GetHeight();
    std::copy_n(background.data(), 4, view.background.begin());
    view.shows_render = shows(HdRenderTagTokens->render);
    view.shows_proxy = shows(HdRenderTagTokens->proxy);
    view.shows_guide = shows(HdRenderTagTokens->guide);
    const bool is_new = delegate_.draw(view);

    const Drawing *const drawing = delegate_.drawing();
    const auto hand_over = [&](const Wanted &wanted, auto copy) {
        Buffer *const buffer = wanted.buffer;
        if (!buffer) {
            return;
        }
        // A host may make its buffers anew though the picture stays the same.
        if (is_new || buffer->is_empty()) {
            const bool fits = buffer->GetWidth() == view.width && buffer->GetHeight() == view.height;
            if (!fits || !drawing || !(drawing->*copy)(buffer->bytes())) {
                buffer->fill(wanted.nothing);
            }
        }
        buffer->set_finished(delegate_.is_finished());
    };
    hand_over(colors, &Drawing::copy_colors);
    hand_over(depths, &Drawing::copy_depths);
}

} // namespace n3::usdview
