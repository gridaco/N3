// What a material does, as Hydra has it.

#include <string>
#include <utility>

#include <pxr/base/gf/matrix3d.h>
#include <pxr/base/gf/matrix4d.h>
#include <pxr/base/gf/vec2f.h>
#include <pxr/base/gf/vec3f.h>
#include <pxr/base/gf/vec4f.h>
#include <pxr/imaging/hd/materialConnectionSchema.h>
#include <pxr/imaging/hd/materialNetworkSchema.h>
#include <pxr/imaging/hd/materialNodeParameterSchema.h>
#include <pxr/imaging/hd/materialNodeSchema.h>
#include <pxr/imaging/hd/materialSchema.h>
#include <pxr/usd/sdf/assetPath.h>

#include "n3-hydra/src/ask.h"
#include "n3-hydra/src/bridge.rs.h"
#include "n3-hydra/src/hydra.h"

using namespace pxr;

namespace n3::hydra {
namespace {

// The numbers in a value, if it has as many as this type and can become one.
template <class Numbers> bool Copy(const VtValue &value, rust::Vec<float> &out) {
    // The answer is empty for a number that does not fit.
    const VtValue copy = value.CanCast<Numbers>() ? VtValue::Cast<Numbers>(value) : VtValue();
    if (!copy.IsHolding<Numbers>()) {
        return false;
    }
    const Numbers &numbers = copy.UncheckedGet<Numbers>();
    if constexpr (std::is_same_v<Numbers, float>) {
        out.push_back(numbers);
    } else {
        constexpr size_t count = sizeof(numbers) / sizeof(*numbers.data());
        for (size_t i = 0; i < count; ++i) {
            out.push_back(float(numbers.data()[i]));
        }
    }
    return true;
}

void Fill(Input &out, const VtValue &value) {
    if (value.IsHolding<SdfAssetPath>()) {
        const auto &file = value.UncheckedGet<SdfAssetPath>();
        out.is_found = !file.GetResolvedPath().empty();
        out.file = Text(out.is_found ? file.GetResolvedPath() : file.GetAssetPath());
    } else if (value.IsHolding<TfToken>()) {
        out.word = Text(value.UncheckedGet<TfToken>().GetString());
    } else if (value.IsHolding<std::string>()) {
        out.word = Text(value.UncheckedGet<std::string>());
    } else if (!Copy<float>(value, out.numbers) && !Copy<GfVec2f>(value, out.numbers) &&
               !Copy<GfVec3f>(value, out.numbers) && !Copy<GfVec4f>(value, out.numbers) &&
               !Copy<GfMatrix3d>(value, out.numbers) && !Copy<GfMatrix4d>(value, out.numbers)) {
        out.unknown = Text(value.GetTypeName());
    }
}

Input Connected(const TfToken &name, const HdMaterialConnectionSchema &connection) {
    Input out{};
    out.name = Text(name.GetString());
    out.node = Text(ValueOr(connection.GetUpstreamNodePath(), TfToken()).GetString());
    out.result = Text(ValueOr(connection.GetUpstreamNodeOutputName(), TfToken()).GetString());
    return out;
}

Node NodeOf(const TfToken &name, const HdMaterialNodeSchema &node) {
    Node out{};
    out.name = Text(name.GetString());
    out.identifier = Text(ValueOr(node.GetNodeIdentifier(), TfToken()).GetString());
    const auto connections = node.GetInputConnections();
    for (const TfToken &input : connections.GetNames()) {
        // Several can be there, but no renderer knows what to do with more than one.
        const auto all = connections.Get(input);
        Input one = Connected(input, all.GetElement(0));
        one.others = all.GetNumElements() - 1;
        out.inputs.push_back(std::move(one));
    }
    const auto parameters = node.GetParameters();
    for (const TfToken &input : parameters.GetNames()) {
        const auto parameter = parameters.Get(input);
        const auto source = parameter.GetValue();
        const VtValue value = source ? source->GetValue(0.0f) : VtValue();
        if (!value.IsEmpty()) {
            Input one{};
            one.name = Text(input.GetString());
            Fill(one, value);
            one.color_space = Text(ValueOr(parameter.GetColorSpace(), TfToken()).GetString());
            out.inputs.push_back(std::move(one));
        }
    }
    return out;
}

} // namespace

rust::Vec<Network> Hydra::networks(rust::Str material) const {
    return OrThrow([&] {
        rust::Vec<Network> out;
        const auto all = HdMaterialSchema::GetFromParent(DataAt(*scene_, PathOf(material)));
        for (const TfToken &renderers : all.GetRenderContexts()) {
            if (renderers == HdMaterialSchemaTokens->all) {
                continue; // the same nodes again, and those that nothing leads to
            }
            const auto network = all.GetMaterialNetwork(renderers);
            Network one{};
            one.renderers = Text(renderers.GetString());
            const auto nodes = network.GetNodes();
            for (const TfToken &name : nodes.GetNames()) {
                one.nodes.push_back(NodeOf(name, nodes.Get(name)));
            }
            const auto terminals = network.GetTerminals();
            for (const TfToken &name : terminals.GetNames()) {
                one.results.push_back(Connected(name, terminals.Get(name)));
            }
            out.push_back(std::move(one));
        }
        return out;
    });
}

} // namespace n3::hydra
