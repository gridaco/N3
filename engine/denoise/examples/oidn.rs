//! Metal alone is insufficient. A virtual Mac can draw while Intel rejects its device.

use std::process::ExitCode;

use n3_denoise::{Error, Moving, Still};

#[path = "../src/testing.rs"]
#[allow(dead_code, reason = "the tests need more of it")]
mod testing;

fn main() -> Result<ExitCode, Error> {
    let gpu = testing::Gpu::open();
    println!(
        "MetalFX temporal denoising supported: {}",
        Moving::is_supported(&gpu.device)
    );
    match Still::open(&gpu.device, &gpu.queue, &testing::intel()) {
        Ok(_) => {
            println!("Open Image Denoise accepts this Metal device.");
            Ok(ExitCode::SUCCESS)
        }
        Err(Error::Unsupported(reason)) => {
            println!("Open Image Denoise is unavailable on this Mac. {reason}");
            Ok(ExitCode::from(77))
        }
        Err(error) => Err(error),
    }
}
