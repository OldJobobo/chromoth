use bytemuck::{Pod, Zeroable};
use wgpu::util::DeviceExt;

use crate::passes::{workgroups_16, GpuBatch};

const POST_FX_BASIC_WGSL: &str = include_str!("shaders/post_fx_basic.wgsl");
const POST_FX_COMP_WGSL: &str = include_str!("shaders/post_fx_composite.wgsl");
const NTSC_VHS_WGSL: &str = include_str!("shaders/ntsc_vhs.wgsl");
const FEEDBACK_LOOP_WGSL: &str = include_str!("shaders/feedback_loop.wgsl");

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct BasicFxUniform {
    pub width: u32,
    pub height: u32,
    pub op: u32,
    pub mode: u32,
    pub p0: f32,
    pub p1: f32,
    pub p2: f32,
    pub p3: f32,
    pub p4: f32,
    pub p5: f32,
    pub p6: f32,
    pub p7: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct GlowCompUniform {
    width: u32,
    height: u32,
    mode: u32,
    _pad: u32,
    gain: f32,
    _p1: f32,
    _p2: f32,
    _p3: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct NtscUniform {
    pub width: u32,
    pub height: u32,
    pub pass_mode: u32,
    pub stepped: u32,
    pub bleed: f32,
    pub ring: f32,
    pub crawl: f32,
    pub jitter: f32,
    pub head: f32,
    pub snow_amt: f32,
    pub curve: f32,
    pub comets: f32,
    pub phase: f32,
    pub subcarrier_step: f32,
    pub spatial_scale: f32,
    pub res_scale: f32,
    pub i_radius: u32,
    pub q_radius: u32,
    pub chroma_lag: i32,
    pub head_rows: u32,
    pub seam_h: u32,
    pub tear_center: i32,
    pub dc_step: u32,
    pub d1: u32,
    pub d2: u32,
    pub _p0: u32,
    pub _p1: u32,
    pub _p2: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct FeedbackUniform {
    pub width: u32,
    pub height: u32,
    pub has_prev: u32,
    pub blend_mode: u32,
    pub decay: f32,
    pub zoom_inv: f32,
    pub rot_rad: f32,
    pub hue_rad: f32,
    pub phase: f32,
    pub _p0: f32,
    pub _p1: f32,
    pub _p2: f32,
}

impl<'a> GpuBatch<'a> {
    fn dispatch_basic_fx(&mut self, u: BasicFxUniform, label: &'static str) -> Result<(), String> {
        let pipe = self.get_or_create_pipeline_with_helpers(
            "post_fx_basic",
            POST_FX_BASIC_WGSL,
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

    pub fn run_chromatic_aberration(
        &mut self,
        offset_x: f32,
        offset_y: f32,
        radial: f32,
        mix: f32,
        s: f32,
    ) -> Result<(), String> {
        let m = mix.clamp(0.0, 1.0);
        if m <= 1e-4 {
            return Ok(());
        }
        self.dispatch_basic_fx(
            BasicFxUniform {
                width: self.width,
                height: self.height,
                op: 0,
                mode: 0,
                p0: offset_x * s,
                p1: offset_y * s,
                p2: radial.clamp(0.0, 1.0) * 18.0 * s,
                p3: m,
                p4: 0.0,
                p5: 0.0,
                p6: 0.0,
                p7: 0.0,
            },
            "chromatic_aberration",
        )
    }

    pub fn run_tint(&mut self, color: [u8; 3], opacity: f32, blend_mode: u32) -> Result<(), String> {
        let op = opacity.clamp(0.0, 1.0);
        if op <= 1e-4 {
            return Ok(());
        }
        self.dispatch_basic_fx(
            BasicFxUniform {
                width: self.width,
                height: self.height,
                op: 1,
                mode: blend_mode,
                p0: color[0] as f32 / 255.0,
                p1: color[1] as f32 / 255.0,
                p2: color[2] as f32 / 255.0,
                p3: op,
                p4: 0.0,
                p5: 0.0,
                p6: 0.0,
                p7: 0.0,
            },
            "tint",
        )
    }

    pub fn run_thermal(
        &mut self,
        palette_mode: u32,
        shift: f32,
        contrast: f32,
        contours: f32,
        mix: f32,
        preserve_black: bool,
    ) -> Result<(), String> {
        let m = mix.clamp(0.0, 1.0);
        if m <= 0.002 {
            return Ok(());
        }
        self.dispatch_basic_fx(
            BasicFxUniform {
                width: self.width,
                height: self.height,
                op: 2,
                mode: palette_mode,
                p0: shift.clamp(-1.0, 1.0),
                p1: contrast.clamp(0.4, 2.5),
                p2: contours.clamp(0.0, 1.0),
                p3: m,
                p4: if preserve_black { 1.0 } else { 0.0 },
                p5: 0.0,
                p6: 0.0,
                p7: 0.0,
            },
            "thermal",
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn run_displacement(
        &mut self,
        mode: u32,
        strength: f32,
        scale: f32,
        angle: f32,
        phase: f32,
        refract_chroma: f32,
        s: f32,
    ) -> Result<(), String> {
        let amt = strength.clamp(0.0, 1.0);
        if amt <= 0.002 {
            return Ok(());
        }
        let base_sc = scale.clamp(4.0, 96.0);
        let sc = (base_sc * s).clamp(2.0, 512.0);
        let rad = angle.to_radians();
        let (sin_a, cos_a) = rad.sin_cos();
        self.dispatch_basic_fx(
            BasicFxUniform {
                width: self.width,
                height: self.height,
                op: 3,
                mode,
                p0: amt,
                p1: sc,
                p2: base_sc,
                p3: phase,
                p4: sin_a,
                p5: cos_a,
                p6: rad,
                p7: refract_chroma.clamp(0.0, 1.0),
            },
            "displacement",
        )
    }

    pub fn run_sharpen(&mut self, amount: f32, radius: f32, s: f32) -> Result<(), String> {
        let amt = amount.clamp(0.0, 3.0);
        if amt <= 1e-4 {
            return Ok(());
        }
        let r = (radius.clamp(0.5, 12.0) * s).clamp(0.5, 96.0).round().max(1.0) as u32;
        let src_v = self.src_tex().create_view(&wgpu::TextureViewDescriptor::default());
        let tmp_v = self.scratch_a().create_view(&wgpu::TextureViewDescriptor::default());
        let blur_v = self.scratch_b().create_view(&wgpu::TextureViewDescriptor::default());
        self.run_anisotropic_box_blur(&src_v, &tmp_v, &blur_v, r, r)?;

        let comp_pipe = self.get_or_create_pipeline_with_helpers(
            "post_fx_composite",
            POST_FX_COMP_WGSL,
            "main",
        )?;
        let ubuf = self
            .ctx
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("sharpen_comp"),
                contents: bytemuck::bytes_of(&GlowCompUniform {
                    width: self.width,
                    height: self.height,
                    mode: 1,
                    _pad: 0,
                    gain: amt,
                    _p1: 0.0,
                    _p2: 0.0,
                    _p3: 0.0,
                }),
                usage: wgpu::BufferUsages::UNIFORM,
            });
        let dst_v = self.dst_tex().create_view(&wgpu::TextureViewDescriptor::default());
        let bg = self.ctx.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("sharpen_comp_bg"),
            layout: &comp_pipe.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: ubuf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&src_v) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&blur_v) },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&blur_v) },
                wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(&blur_v) },
                wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::TextureView(&dst_v) },
            ],
        });
        {
            let mut pass = self.encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("sharpen_comp"),
                timestamp_writes: None,
            });
            pass.set_pipeline(&comp_pipe);
            pass.set_bind_group(0, &bg, &[]);
            pass.dispatch_workgroups(workgroups_16(self.width), workgroups_16(self.height), 1);
        }
        self.swap();
        Ok(())
    }

    pub fn run_epsilon_glow(
        &mut self,
        threshold: f32,
        intensity: f32,
        radius: f32,
        soft_knee: f32,
        tint: Option<[u8; 3]>,
        s: f32,
    ) -> Result<(), String> {
        let gain = intensity.clamp(0.0, 3.0);
        if gain <= 1e-4 {
            return Ok(());
        }
        let thresh = threshold.clamp(0.0, 1.0);
        let knee = soft_knee.clamp(0.005, 0.5);
        let rad = (radius.clamp(1.0, 64.0) * s).clamp(1.0, 256.0);
        let (has_tint, tr, tg, tb) = match tint {
            Some(c) => (1.0, c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0),
            None => (0.0, 0.0, 0.0, 0.0),
        };

        let ext_pipe = self.get_or_create_pipeline_with_helpers(
            "post_fx_basic",
            POST_FX_BASIC_WGSL,
            "main",
        )?;
        let ext_u = self
            .ctx
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("epsilon_extract_u"),
                contents: bytemuck::bytes_of(&BasicFxUniform {
                    width: self.width,
                    height: self.height,
                    op: 4,
                    mode: 0,
                    p0: thresh,
                    p1: knee,
                    p2: has_tint,
                    p3: tr,
                    p4: tg,
                    p5: tb,
                    p6: 0.0,
                    p7: 0.0,
                }),
                usage: wgpu::BufferUsages::UNIFORM,
            });
        let src_v = self.src_tex().create_view(&wgpu::TextureViewDescriptor::default());
        let emit_v = self.scratch_d().create_view(&wgpu::TextureViewDescriptor::default());
        let tmp_v = self.dst_tex().create_view(&wgpu::TextureViewDescriptor::default());
        let oct1_v = self.scratch_a().create_view(&wgpu::TextureViewDescriptor::default());
        let oct2_v = self.scratch_b().create_view(&wgpu::TextureViewDescriptor::default());
        let oct3_v = self.scratch_c().create_view(&wgpu::TextureViewDescriptor::default());

        let ext_bg = self.ctx.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("epsilon_extract_bg"),
            layout: &ext_pipe.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: ext_u.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&src_v) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&emit_v) },
            ],
        });
        {
            let mut pass = self.encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("epsilon_extract"),
                timestamp_writes: None,
            });
            pass.set_pipeline(&ext_pipe);
            pass.set_bind_group(0, &ext_bg, &[]);
            pass.dispatch_workgroups(workgroups_16(self.width), workgroups_16(self.height), 1);
        }

        let r1 = (rad * 0.28).round().max(1.0) as u32;
        let r2 = ((rad * 0.45).round().max(1.0) * 2.0) as u32;
        let r3 = ((rad * 0.65).round().max(1.0) * 4.0) as u32;
        self.run_anisotropic_box_blur(&emit_v, &tmp_v, &oct1_v, r1, r1)?;
        self.run_anisotropic_box_blur(&emit_v, &tmp_v, &oct2_v, r2, r2)?;
        self.run_anisotropic_box_blur(&oct2_v, &tmp_v, &oct3_v, r3, r3)?;

        let comp_pipe = self.get_or_create_pipeline_with_helpers(
            "post_fx_composite",
            POST_FX_COMP_WGSL,
            "main",
        )?;
        let comp_u = self
            .ctx
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("epsilon_comp_u"),
                contents: bytemuck::bytes_of(&GlowCompUniform {
                    width: self.width,
                    height: self.height,
                    mode: 0,
                    _pad: 0,
                    gain,
                    _p1: 0.0,
                    _p2: 0.0,
                    _p3: 0.0,
                }),
                usage: wgpu::BufferUsages::UNIFORM,
            });
        let dst_v = self.dst_tex().create_view(&wgpu::TextureViewDescriptor::default());
        let comp_bg = self.ctx.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("epsilon_comp_bg"),
            layout: &comp_pipe.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: comp_u.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&src_v) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&oct1_v) },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&oct2_v) },
                wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(&oct3_v) },
                wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::TextureView(&dst_v) },
            ],
        });
        {
            let mut pass = self.encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("epsilon_comp"),
                timestamp_writes: None,
            });
            pass.set_pipeline(&comp_pipe);
            pass.set_bind_group(0, &comp_bg, &[]);
            pass.dispatch_workgroups(workgroups_16(self.width), workgroups_16(self.height), 1);
        }
        self.swap();
        Ok(())
    }

    pub fn run_ntsc_vhs(&mut self, mut u: NtscUniform) -> Result<(), String> {
        let pipe = self.get_or_create_pipeline_with_helpers("ntsc_vhs", NTSC_VHS_WGSL, "main")?;
        let src_v = self.src_tex().create_view(&wgpu::TextureViewDescriptor::default());
        let yiq_v = self.scratch_a().create_view(&wgpu::TextureViewDescriptor::default());
        let sig_v = self.scratch_b().create_view(&wgpu::TextureViewDescriptor::default());
        let dst_v = self.dst_tex().create_view(&wgpu::TextureViewDescriptor::default());

        let run_pass = |enc: &mut wgpu::CommandEncoder,
                        u_val: NtscUniform,
                        in_v: &wgpu::TextureView,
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
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(out_v) },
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
        run_pass(&mut self.encoder, u, &src_v, &yiq_v, "ntsc_yiq");

        u.pass_mode = 1;
        if u.curve > 0.005 {
            run_pass(&mut self.encoder, u, &yiq_v, &sig_v, "ntsc_signal");
            u.pass_mode = 2;
            run_pass(&mut self.encoder, u, &sig_v, &dst_v, "ntsc_crt");
        } else {
            run_pass(&mut self.encoder, u, &yiq_v, &dst_v, "ntsc_signal");
        }
        self.swap();
        Ok(())
    }

    pub fn run_feedback_loop(
        &mut self,
        layer_id: &str,
        frame_index: u32,
        prev_rgba: Option<&[u8]>,
        mut u: FeedbackUniform,
    ) -> Result<(), String> {
        if u.decay <= 0.005 {
            return Ok(());
        }
        let pipe = self.get_or_create_pipeline_with_helpers(
            "feedback_loop",
            FEEDBACK_LOOP_WGSL,
            "main",
        )?;

        if let Some(rgba) = prev_rgba {
            self.upload_rgba8_to_scratch_d(rgba)?;
            u.has_prev = 1;
        } else {
            u.has_prev = 0;
        }

        let cur_v = self.src_tex().create_view(&wgpu::TextureViewDescriptor::default());
        let prev_v = if prev_rgba.is_some() {
            self.scratch_d().create_view(&wgpu::TextureViewDescriptor::default())
        } else {
            self.src_tex().create_view(&wgpu::TextureViewDescriptor::default())
        };
        let dst_v = self.dst_tex().create_view(&wgpu::TextureViewDescriptor::default());

        let ub = self
            .ctx
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("feedback_loop_u"),
                contents: bytemuck::bytes_of(&u),
                usage: wgpu::BufferUsages::UNIFORM,
            });
        let bg = self.ctx.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("feedback_loop_bg"),
            layout: &pipe.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: ub.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&cur_v) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&prev_v) },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&dst_v) },
            ],
        });
        {
            let mut pass = self.encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("feedback_loop"),
                timestamp_writes: None,
            });
            pass.set_pipeline(&pipe);
            pass.set_bind_group(0, &bg, &[]);
            pass.dispatch_workgroups(workgroups_16(self.width), workgroups_16(self.height), 1);
        }
        self.swap();
        let _ = (layer_id, frame_index);
        Ok(())
    }
}
