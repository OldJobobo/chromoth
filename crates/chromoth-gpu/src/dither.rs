use bytemuck::{Pod, Zeroable};
use wgpu::util::DeviceExt;

use crate::passes::GpuBatch;

const DITHER_PARALLEL_WGSL: &str = include_str!("shaders/dither_parallel.wgsl");

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct ParallelDitherUniform {
    pub width: u32,
    pub height: u32,
    pub algo: u32,
    pub quant_mode: u32,
    pub depth: u32,
    pub preserve_alpha: u32,
    pub _p0: u32,
    pub _p1: u32,
    pub bias: f32,
    pub step_amp: f32,
    pub cell_size: f32,
    pub _f3: f32,
    pub ramp_rgb: [[f32; 4]; 32],
    pub ramp_oklab: [[f32; 4]; 32],
}

impl<'a> GpuBatch<'a> {
    pub fn run_parallel_dither(&mut self, u: ParallelDitherUniform) -> Result<(), String> {
        let pipe = self.get_or_create_pipeline_with_helpers(
            "dither_parallel",
            DITHER_PARALLEL_WGSL,
            "main",
        )?;
        let ubuf = self
            .ctx
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("dither_parallel_u"),
                contents: bytemuck::bytes_of(&u),
                usage: wgpu::BufferUsages::UNIFORM,
            });
        self.dispatch_1to1(&pipe, &ubuf, "dither_parallel");
        Ok(())
    }
}
