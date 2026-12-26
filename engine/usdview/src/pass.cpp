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

} // namespace

void Pass::_Execute(const HdRenderPassStateSharedPtr &state, const TfTokenVector &purposes) {
    Buffer *colors = nullptr;
    Buffer *depths = nullptr;
    GfVec4f background(0.0f);
    for (const HdRenderPassAovBinding &binding : state->GetAovBindings()) {
        HdBprim *found = binding.renderBuffer;
        if (!found) {
            found = GetRenderIndex()->GetBprim(HdPrimTypeTokens->renderBuffer, binding.renderBufferId);
        }
        auto *const buffer = static_cast<Buffer *>(found);
        if (!buffer) {
            continue;
        }
        buffer->fill(binding.clearValue);
        if (binding.aovName == HdAovTokens->color && buffer->GetFormat() == HdFormatFloat16Vec4) {
            colors = buffer;
            background = binding.clearValue.GetWithDefault<GfVec4f>(background);
        } else if (binding.aovName == HdAovTokens->depth && buffer->GetFormat() == HdFormatFloat32) {
            depths = buffer;
        } else {
            TF_WARN("N3 does not draw `%s` in this format.", binding.aovName.GetText());
        }
    }
    if (!colors) {
        return;
    }

    const auto shows = [&](const TfToken &purpose) {
        return std::find(purposes.begin(), purposes.end(), purpose) != purposes.end();
    };
    View view;
    view.to_camera = Rows(state->GetWorldToViewMatrix());
    view.to_picture = Rows(state->GetProjectionMatrix());
    view.camera = state->GetCamera() ? state->GetCamera()->GetId().GetString() : std::string();
    view.width = colors->GetWidth();
    view.height = colors->GetHeight();
    std::copy_n(background.data(), 4, view.background.begin());
    view.shows_render = shows(HdRenderTagTokens->render);
    view.shows_proxy = shows(HdRenderTagTokens->proxy);
    view.shows_guide = shows(HdRenderTagTokens->guide);
    if (delegate_.draw(view)) {
        delegate_.drawing().copy_colors(colors->bytes());
        if (depths && depths->GetWidth() == view.width && depths->GetHeight() == view.height) {
            delegate_.drawing().copy_depths(depths->bytes());
        }
    }
    for (Buffer *const buffer : {colors, depths}) {
        if (buffer) {
            buffer->set_finished(delegate_.is_finished());
        }
    }
}

} // namespace n3::usdview
