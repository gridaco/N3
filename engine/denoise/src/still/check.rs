use std::ptr::NonNull;

use objc2::rc::Retained;
use objc2_foundation::{NSRange, NSString, ns_string};
use objc2_metal::{
    MTLBlitCommandEncoder, MTLBuffer, MTLCommandBuffer, MTLCommandEncoder,
    MTLComputeCommandEncoder, MTLComputePipelineState, MTLDevice, MTLLibrary, MTLSize,
};

use super::sheet::{MARGIN, Sheet};
use crate::Error;
use crate::metal::{self, Memory};

/// Notices what nobody has painted, and prepares the picture for Intel's library.
///
/// wgpu does not say when the card has lost some of the painting. So every pixel is marked
/// before, and afterwards no mark may be left.
pub(super) struct Check {
    look: Retained<metal::Program>,
    surround: Retained<metal::Program>,
    /// Not zero when a mark was left.
    is_left: Memory,
}

/// The byte that marks a pixel. As numbers these are neither finite nor what a shader makes
/// when it divides by zero.
const MARK: u8 = 0xff;

/// What the programs know about the sheets.
#[repr(C)]
struct Shape {
    size: [u32; 2],
    /// Pixels from one row to the next, with the margin.
    row: u32,
    margin: u32,
}

const SOURCE: &str = "
#include <metal_stdlib>
using namespace metal;

struct Shape {
    uint2 size;
    uint row;
    uint margin;
};

// Looks at each pixel of the picture.
kernel void look(
    device uint4* color [[buffer(0)]],
    device const uint2* surface [[buffer(1)]],
    device const uint2* normal [[buffer(2)]],
    constant Shape& shape [[buffer(3)]],
    device atomic_uint& is_left [[buffer(4)]],
    uint2 at [[thread_position_in_grid]]
) {
    at += shape.margin;
    uint index = at.y * shape.row + at.x;
    uint4 pixel = color[index];
    if (all(pixel == ~0u) || all(surface[index] == ~0u) || all(normal[index] == ~0u)) {
        atomic_store_explicit(&is_left, 1, memory_order_relaxed);
    }
    // Intel's library first measures how bright the whole picture is. A single infinite pixel
    // would make all others black.
    const uint EXPONENT = 0x7f800000;
    if (any((pixel.rgb & EXPONENT) == EXPONENT)) {
        color[index].rgb = 0;
    }
}

// Fills the margin with a mirror image, which folds back and forth if the picture is small.
kernel void surround(
    device uint4* color [[buffer(0)]],
    device uint2* surface [[buffer(1)]],
    device uint2* normal [[buffer(2)]],
    constant Shape& shape [[buffer(3)]],
    uint2 at [[thread_position_in_grid]]
) {
    int2 size = int2(shape.size);
    int2 place = int2(at) - int(shape.margin);
    int2 fold = (place % (2 * size) + 2 * size) % (2 * size);
    int2 inside = select(fold, 2 * size - 1 - fold, fold >= size);
    if (all(inside == place)) {
        return;
    }
    uint2 from = uint2(inside) + shape.margin;
    uint source = from.y * shape.row + from.x;
    uint index = at.y * shape.row + at.x;
    color[index] = color[source];
    surface[index] = surface[source];
    normal[index] = normal[source];
}
";

impl Check {
    pub fn new(device: &metal::Device) -> Result<Self, Error> {
        let library = device
            .newLibraryWithSource_options_error(&NSString::from_str(SOURCE), None)
            .map_err(|error| Error::Device(error.localizedDescription().to_string()))?;
        let program = |name: &NSString| {
            let function = library
                .newFunctionWithName(name)
                .ok_or_else(|| Error::Device(format!("nobody has written {name}")))?;
            device
                .newComputePipelineStateWithFunction_error(&function)
                .map_err(|error| Error::Device(error.localizedDescription().to_string()))
        };
        Ok(Self {
            look: program(ns_string!("look"))?,
            surround: program(ns_string!("surround"))?,
            is_left: Memory::new(device, size_of::<u32>(), "a number")?,
        })
    }

    /// Marks every pixel. Nobody may be painting or checking.
    pub fn mark(&self, commands: &metal::Commands, sheets: [&Sheet; 3]) {
        // SAFETY: the memory is as large as the number, and the card is not using it.
        unsafe { self.is_left.contents().cast::<u32>().write(0) };
        let Some(pass) = commands.blitCommandEncoder() else {
            return;
        };
        for sheet in sheets {
            let all = NSRange::new(0, sheet.bytes());
            pass.fillBuffer_range_value(&sheet.memory, all, MARK);
        }
        pass.endEncoding();
    }

    /// Looks for marks, takes numbers out of the color that are not finite, and fills the
    /// margins.
    pub fn look(&self, commands: &metal::Commands, [color, surface, normal]: [&Sheet; 3]) {
        let Some(pass) = commands.computeCommandEncoder() else {
            return;
        };
        let size = color.size();
        let shape = Shape {
            size,
            row: color.whole[0] as u32,
            margin: MARGIN as u32,
        };
        // SAFETY: these are the buffers and numbers that both programs name, and both stay
        // within the sheets.
        unsafe {
            for (index, sheet) in [color, surface, normal].into_iter().enumerate() {
                pass.setBuffer_offset_atIndex(Some(&sheet.memory), 0, index);
            }
            pass.setBytes_length_atIndex(NonNull::from(&shape).cast(), size_of::<Shape>(), 3);
            pass.setBuffer_offset_atIndex(Some(&self.is_left), 0, 4);
        }
        // One after the other, as Metal does it unless it is told otherwise.
        for (program, [width, height]) in [
            (&self.look, size.map(|side| side as usize)),
            (&self.surround, color.whole),
        ] {
            pass.setComputePipelineState(program);
            let across = program.threadExecutionWidth();
            let size = |width, height| MTLSize {
                width,
                height,
                depth: 1,
            };
            pass.dispatchThreads_threadsPerThreadgroup(
                size(width, height),
                size(across, program.maxTotalThreadsPerThreadgroup() / across),
            );
        }
        pass.endEncoding();
    }

    /// Whether everything was painted, once the card is done with [`Self::look`].
    pub fn is_all_painted(&self) -> bool {
        // SAFETY: the memory is as large as the number, and the card is not using it.
        unsafe { self.is_left.contents().cast::<u32>().read_volatile() == 0 }
    }
}
