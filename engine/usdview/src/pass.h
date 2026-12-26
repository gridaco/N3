// Fills the buffers of the host, a little better every time that it asks.
#pragma once

#include <pxr/imaging/hd/renderPass.h>

#include "n3-usdview/src/delegate.h"

namespace n3::usdview {

class Pass final : public pxr::HdRenderPass {
  public:
    Pass(pxr::HdRenderIndex *index, const pxr::HdRprimCollection &collection, Delegate &delegate)
        : HdRenderPass(index, collection), delegate_(delegate) {}

    bool IsConverged() const override { return delegate_.is_finished(); }

  protected:
    void _Execute(const pxr::HdRenderPassStateSharedPtr &state, const pxr::TfTokenVector &purposes) override;

  private:
    Delegate &delegate_;
};

} // namespace n3::usdview
