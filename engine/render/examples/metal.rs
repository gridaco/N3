//! Can this Mac run the drawing tests? Exit 77 only for missing hardware or limits.
//! A device failure, shader error or wrong pixel is a test failure.

use std::process::ExitCode;

use n3_render::glam::{DAffine3, UVec2, Vec3};
use n3_render::{Camera, Needs, Projection, RaySearch, Renderer, Sky, wgpu};

fn main() -> Result<ExitCode, Box<dyn std::error::Error>> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends: wgpu::Backends::METAL,
        flags: Needs::flags(),
        ..wgpu::InstanceDescriptor::new_without_display_handle()
    });
    let adapter = match pollster::block_on(instance.request_adapter(&Default::default())) {
        Err(wgpu::RequestAdapterError::NotFound { .. }) => {
            println!("No Metal adapter. Drawing tests need another Mac.");
            return Ok(ExitCode::from(77));
        }
        other => other?,
    };
    println!("Metal adapter: {}", adapter.get_info().name);
    let needs = Needs::of(&adapter, RaySearch::Software);
    if !needs.limits.check_limits(&adapter.limits()) {
        needs
            .limits
            .check_limits_with_fail_fn(&adapter.limits(), false, |name, needed, found| {
                println!("Insufficient {name}: need {needed}, found {found}.");
            });
        return Ok(ExitCode::from(77));
    }
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        required_features: needs.features,
        required_limits: needs.limits,
        ..Default::default()
    }))?;
    let mut renderer = Renderer::new(&device, &queue, RaySearch::Software)?;
    let mut scene = renderer.new_scene()?;
    scene.set_sky(Sky::even(Vec3::ONE))?;
    let camera = Camera::centered(DAffine3::IDENTITY, Projection::Perspective, 1.0, 1.0);
    let mut picture = renderer.new_picture(UVec2::ONE, camera)?;
    renderer.finish(&mut scene, &mut picture, 1)?;
    assert_eq!(picture.read_color()?, [Vec3::ONE]);
    println!("Drew a white sky and read back a white pixel.");
    Ok(ExitCode::SUCCESS)
}
