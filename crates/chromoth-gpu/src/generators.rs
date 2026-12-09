use bytemuck::{Pod, Zeroable};
use wgpu::util::DeviceExt;

use crate::passes::{workgroups_16, GpuBatch};

const GENERATORS_WGSL: &str = include_str!("shaders/generators.wgsl");

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct GeneratorUniform {
    pub width: u32,
    pub height: u32,
    pub kind: u32,
    pub seed: u32,
    pub bg_r: f32,
    pub bg_g: f32,
    pub bg_b: f32,
    pub scale: f32,
    pub ca_r: f32,
    pub ca_g: f32,
    pub ca_b: f32,
    pub distortion: f32,
    pub cb_r: f32,
    pub cb_g: f32,
    pub cb_b: f32,
    pub phase: f32,
    pub angle_rad: f32,
    pub sin_a: f32,
    pub cos_a: f32,
    pub _p0: f32,
}

impl<'a> GpuBatch<'a> {
    pub fn run_generator(&mut self, u: GeneratorUniform) -> Result<(), String> {
        let pipe = self.get_or_create_pipeline_with_helpers(
            "procedural_generators",
            GENERATORS_WGSL,
            "main",
        )?;
        let ubuf = self
            .ctx
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("generator_u"),
                contents: bytemuck::bytes_of(&u),
                usage: wgpu::BufferUsages::UNIFORM,
            });
        let dst_v = self
            .dst_tex()
            .create_view(&wgpu::TextureViewDescriptor::default());
        let bg = self.ctx.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("generator_bg"),
            layout: &pipe.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: ubuf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&dst_v),
                },
            ],
        });
        {
            let mut pass = self
                .encoder
                .begin_compute_pass(&wgpu::ComputePassDescriptor {
                    label: Some("procedural_generator"),
                    timestamp_writes: None,
                });
            pass.set_pipeline(&pipe);
            pass.set_bind_group(0, &bg, &[]);
            pass.dispatch_workgroups(workgroups_16(self.width), workgroups_16(self.height), 1);
        }
        self.swap();
        Ok(())
    }
}
