use bytemuck::{Pod, Zeroable};
use wgpu::util::DeviceExt;

use crate::passes::{workgroups_16, GpuBatch};

const SCAN_PROCESSOR_WGSL: &str = include_str!("shaders/scan_processor.wgsl");
const CRT_MONITOR_WGSL: &str = include_str!("shaders/crt_monitor.wgsl");
const ANALOG_CHAIN_WGSL: &str = include_str!("shaders/analog_studio_chain.wgsl");
const SIGNAL_FAULTS_WGSL: &str = include_str!("shaders/signal_faults.wgsl");

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct ScanProcessorUniform {
    pub width: u32,
    pub height: u32,
    pub is_vertical: u32,
    pub n_lines: u32,
    pub color_mode: u32,
    pub max_ahead: i32,
    pub _p0: u32,
    pub _p1: u32,
    pub yaw: f32,
    pub pitch: f32,
    pub line_step: f32,
    pub beam_w: f32,
    pub halo_w: f32,
    pub disp_gain: f32,
    pub glow: f32,
    pub occ: f32,
    pub bg_k: f32,
    pub _f1: f32,
    pub _f2: f32,
    pub _f3: f32,
    pub stops: [[f32; 4]; 5],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct CrtMonitorUniform {
    pub width: u32,
    pub height: u32,
    pub _p0: u32,
    pub _p1: u32,
    pub bul: f32,
    pub yaw: f32,
    pub pitch: f32,
    pub s_size: f32,
    pub phos: f32,
    pub fringe: f32,
    pub scans: f32,
    pub r_bar: f32,
    pub roll_phase: f32,
    pub _f1: f32,
    pub _f2: f32,
    pub _f3: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct AnalogChainUniform {
    pub width: u32,
    pub height: u32,
    pub pass_mode: u32,
    pub has_prev: u32,
    pub frame_index: u32,
    pub delay_px: u32,
    pub d_edge: u32,
    pub _p0: u32,
    pub light: f32,
    pub lag: f32,
    pub outline: f32,
    pub col_mix: f32,
    pub copies: f32,
    pub comets: f32,
    pub lines: f32,
    pub exp_gain: f32,
    pub aperture: f32,
    pub bokeh_r: f32,
    pub phase: f32,
    pub spatial_scale: f32,
    pub stops: [[f32; 4]; 5],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct SignalFaultsUniform {
    pub width: u32,
    pub height: u32,
    pub mode: u32,
    pub seed: u32,
    pub frame_index: u32,
    pub _p0: u32,
    pub _p1: u32,
    pub _p2: u32,
    pub amt: f32,
    pub sc: f32,
    pub rad: f32,
    pub sin_a: f32,
    pub cos_a: f32,
    pub speed: f32,
    pub t_norm: f32,
    pub phase: f32,
    pub spatial_scale: f32,
    pub _f1: f32,
    pub _f2: f32,
    pub _f3: f32,
}

impl<'a> GpuBatch<'a> {
    pub fn run_scan_processor(&mut self, u: ScanProcessorUniform) -> Result<(), String> {
        let pipe = self.get_or_create_pipeline_with_helpers(
            "scan_processor",
            SCAN_PROCESSOR_WGSL,
            "main",
        )?;
        let ubuf = self
            .ctx
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("scan_processor_u"),
                contents: bytemuck::bytes_of(&u),
                usage: wgpu::BufferUsages::UNIFORM,
            });
        self.dispatch_1to1(&pipe, &ubuf, "scan_processor");
        Ok(())
    }

    pub fn run_crt_monitor(&mut self, u: CrtMonitorUniform) -> Result<(), String> {
        let pipe = self.get_or_create_pipeline_with_helpers(
            "crt_monitor",
            CRT_MONITOR_WGSL,
            "main",
        )?;
        let ubuf = self
            .ctx
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("crt_monitor_u"),
                contents: bytemuck::bytes_of(&u),
                usage: wgpu::BufferUsages::UNIFORM,
            });
        self.dispatch_1to1(&pipe, &ubuf, "crt_monitor");
        Ok(())
    }

    pub fn run_analog_studio_chain(
        &mut self,
        layer_id: &str,
        frame_index: u32,
        prev_rgba: Option<&[u8]>,
        mut u: AnalogChainUniform,
    ) -> Result<(), String> {
        let pipe = self.get_or_create_pipeline_with_helpers(
            "analog_studio_chain",
            ANALOG_CHAIN_WGSL,
            "main",
        )?;

        let has_prev = u.lag > 0.005 && prev_rgba.is_some();
        if let Some(rgba) = prev_rgba.filter(|_| u.lag > 0.005) {
            self.upload_rgba8_to_scratch_d(rgba)?;
            u.has_prev = 1;
        } else {
            u.has_prev = 0;
        }

        let src_v = self.src_tex().create_view(&wgpu::TextureViewDescriptor::default());
        let prev_v = if has_prev {
            self.scratch_d().create_view(&wgpu::TextureViewDescriptor::default())
        } else {
            self.src_tex().create_view(&wgpu::TextureViewDescriptor::default())
        };
        let vid_v = self.scratch_a().create_view(&wgpu::TextureViewDescriptor::default());
        let hdr_v = self.scratch_b().create_view(&wgpu::TextureViewDescriptor::default());
        let dst_v = self.dst_tex().create_view(&wgpu::TextureViewDescriptor::default());

        let run_step = |enc: &mut wgpu::CommandEncoder,
                        u_val: AnalogChainUniform,
                        in_v: &wgpu::TextureView,
                        aux_v: &wgpu::TextureView,
                        out_v: &wgpu::TextureView,
                        label: &'static str| {
            let ub = self
                .ctx
                .device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some(label),
                    contents: bytemuck::bytes_of(&u_val),
                    usage: wgpu::BufferUsages::UNIFORM,
                });
            let bg = self.ctx.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(label),
                layout: &pipe.get_bind_group_layout(0),
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: ub.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(in_v) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(aux_v) },
                    wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(out_v) },
                ],
            });
            let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some(label),
                timestamp_writes: None,
            });
            pass.set_pipeline(&pipe);
            pass.set_bind_group(0, &bg, &[]);
            pass.dispatch_workgroups(workgroups_16(u_val.width), workgroups_16(u_val.height), 1);
        };

        u.pass_mode = 0;
        run_step(&mut self.encoder, u, &src_v, &prev_v, &vid_v, "analog_vidicon");

        u.pass_mode = 1;
        run_step(&mut self.encoder, u, &vid_v, &prev_v, &hdr_v, "analog_tube_hdr");

        u.pass_mode = 2;
        run_step(&mut self.encoder, u, &hdr_v, &prev_v, &dst_v, "analog_refilm_bokeh");

        self.swap();
        let _ = (layer_id, frame_index);
        Ok(())
    }

    pub fn run_signal_faults(&mut self, u: SignalFaultsUniform) -> Result<(), String> {
        let pipe = self.get_or_create_pipeline_with_helpers(
            "signal_faults",
            SIGNAL_FAULTS_WGSL,
            "main",
        )?;
        let ubuf = self
            .ctx
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("signal_faults_u"),
                contents: bytemuck::bytes_of(&u),
                usage: wgpu::BufferUsages::UNIFORM,
            });
        self.dispatch_1to1(&pipe, &ubuf, "signal_faults");
        Ok(())
    }
}
