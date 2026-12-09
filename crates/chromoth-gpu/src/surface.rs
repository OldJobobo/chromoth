use bytemuck::{Pod, Zeroable};
use wgpu::util::DeviceExt;

use crate::passes::GpuBatch;

const SURFACE_PACK_WGSL: &str = include_str!("shaders/surface_pack.wgsl");

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct SurfacePackUniform {
    pub width: u32,
    pub height: u32,
    pub op: u32,
    pub seed: u32,
    pub step_px: u32,
    pub has_color: u32,
    pub _p0: u32,
    pub _p1: u32,
    pub f0: f32,
    pub f1: f32,
    pub f2: f32,
    pub f3: f32,
    pub f4: f32,
    pub f5: f32,
    pub f6: f32,
    pub f7: f32,
    pub c_r: f32,
    pub c_g: f32,
    pub c_b: f32,
    pub _c_pad: f32,
}

impl<'a> GpuBatch<'a> {
    pub fn run_surface_pack(&mut self, u: SurfacePackUniform, label: &'static str) -> Result<(), String> {
        let pipe = self.get_or_create_pipeline_with_helpers(
            "surface_pack",
            SURFACE_PACK_WGSL,
            "main",
        )?;
        let ubuf = self
            .ctx
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(label),
                contents: bytemuck::bytes_of(&u),
                usage: wgpu::BufferUsages::UNIFORM,
            });
        self.dispatch_1to1(&pipe, &ubuf, label);
        Ok(())
    }
}
