use bytemuck::{Pod, Zeroable};
use wgpu::util::DeviceExt;

use crate::passes::{workgroups_16, BlurParams, GpuBatch};

const CAMERA_WARP_WGSL: &str = include_str!("shaders/camera_warp.wgsl");
const FILM_STOCK_WGSL: &str = include_str!("shaders/film_stock.wgsl");
const ANAMORPHIC_WGSL: &str = include_str!("shaders/anamorphic.wgsl");
const NOIR_WGSL: &str = include_str!("shaders/noir_atmosphere.wgsl");
const HEAT_FRACTURE_WGSL: &str = include_str!("shaders/heat_fracture.wgsl");
const DISPLAY_OPTICS_WGSL: &str = include_str!("shaders/display_optics.wgsl");

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct CameraWarpUniform {
    pub width: u32,
    pub height: u32,
    pub inv_zoom: f32,
    pub sin_r: f32,
    pub cos_r: f32,
    pub pan_x_px: f32,
    pub pan_y_px: f32,
    pub _pad: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct FilmStockUniform {
    pub width: u32,
    pub height: u32,
    pub stock: u32,
    pub gate: u32,
    pub halation: f32,
    pub grain: f32,
    pub weave_dx: f32,
    pub weave_dy: f32,
    pub flicker: f32,
    pub inv_s: f32,
    pub split_w: f32,
    pub flags: u32,
    pub shadow_r: f32,
    pub shadow_g: f32,
    pub shadow_b: f32,
    pub frame_seed: u32,
    pub highlight_r: f32,
    pub highlight_g: f32,
    pub highlight_b: f32,
    pub lut_size: f32,
    pub dom_min_r: f32,
    pub dom_min_g: f32,
    pub dom_min_b: f32,
    pub _pad0: f32,
    pub dom_max_r: f32,
    pub dom_max_g: f32,
    pub dom_max_b: f32,
    pub _pad1: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct AnamorphicUniform {
    width: u32,
    height: u32,
    pass_mode: u32,
    flare_tint_mode: u32,
    flare: f32,
    flare_thresh: f32,
    mist: f32,
    ts: f32,
    focus_y: f32,
    iris: f32,
    iris_max_open: f32,
    flags: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct NoirUniform {
    pub width: u32,
    pub height: u32,
    pub mode: u32,
    pub seed: u32,
    pub inten: f32,
    pub sc: f32,
    pub warm: f32,
    pub s: f32,
    pub phase: f32,
    pub angle_rad: f32,
    pub sin_a: f32,
    pub cos_a: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct HeatFractureUniform {
    pub width: u32,
    pub height: u32,
    pub mode: u32,
    pub seed: u32,
    pub amt: f32,
    pub sc: f32,
    pub s: f32,
    pub phase: f32,
    pub imp_x: f32,
    pub imp_y: f32,
    pub glass_lx: f32,
    pub glass_ly: f32,
    pub g_seeds: [[f32; 4]; 22],
    pub ray_data: [[f32; 4]; 7],
    pub k_seeds: [[f32; 4]; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct DisplayOpticsUniform {
    pub width: u32,
    pub height: u32,
    pub mode: u32,
    pub _pad: u32,
    pub pitch_canon: f32,
    pub p_px: f32,
    pub intensity: f32,
    pub sin_a: f32,
    pub cos_a: f32,
    pub _pad1: f32,
    pub _pad2: f32,
    pub _pad3: f32,
}

impl FilmStockUniform {
    pub fn gate_only(width: u32, height: u32, gate: u32) -> Self {
        let mut u: Self = Zeroable::zeroed();
        u.width = width;
        u.height = height;
        u.gate = gate;
        u.flags = 8;
        u
    }
}

pub struct FilmStockLutRef<'a> {
    pub content_hash: u64,
    pub size: u32,
    pub domain_min: [f32; 3],
    pub domain_max: [f32; 3],
    pub data: &'a [[f32; 3]],
}

impl<'a> GpuBatch<'a> {
    pub fn run_camera_warp(&mut self, mut params: CameraWarpUniform) -> Result<(), String> {
        params.width = self.width;
        params.height = self.height;
        let pipe = self.get_or_create_pipeline_with_common(
            "cinema_camera_warp",
            CAMERA_WARP_WGSL,
            "main",
        )?;
        let ubuf = self
            .ctx
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("camera_warp_u"),
                contents: bytemuck::bytes_of(&params),
                usage: wgpu::BufferUsages::UNIFORM,
            });
        self.dispatch_1to1(&pipe, &ubuf, "camera_warp");
        Ok(())
    }

    pub fn run_film_stock(
        &mut self,
        mut params: FilmStockUniform,
        spatial_scale: f32,
        lut: Option<FilmStockLutRef<'_>>,
    ) -> Result<(), String> {
        params.width = self.width;
        params.height = self.height;
        let pipe = self.get_or_create_pipeline_with_common(
            "cinema_film_stock",
            FILM_STOCK_WGSL,
            "main",
        )?;

        let src_v = self
            .src_tex()
            .create_view(&wgpu::TextureViewDescriptor::default());
        let scratch_a_v = self
            .scratch_a()
            .create_view(&wgpu::TextureViewDescriptor::default());
        let scratch_b_v = self
            .scratch_b()
            .create_view(&wgpu::TextureViewDescriptor::default());
        let dst_v = self
            .dst_tex()
            .create_view(&wgpu::TextureViewDescriptor::default());

        if params.halation > 1e-4 && (params.flags & 8) == 0 {
            let rad = (11.0 * spatial_scale.max(0.05)).round().clamp(2.0, 48.0) as u32;
            self.dispatch_blur_views(
                &src_v,
                &scratch_a_v,
                BlurParams {
                    width: self.width,
                    height: self.height,
                    mode: 2,
                    radius: 0,
                    sigma: 0.0,
                    threshold: 0.60,
                    soft_knee: 0.96,
                    gain: 1.0,
                },
                "film_halation_extract",
            )?;
            self.run_anisotropic_box_blur(&scratch_a_v, &scratch_b_v, &scratch_a_v, rad, rad)?;
        }

        let (lut_tex, lut_sampler) = {
            let mut luts = self
                .ctx
                .luts
                .lock()
                .map_err(|_| "GPU LUT cache poisoned".to_string())?;
            let tex = if let Some(lref) = lut {
                params.flags |= 4;
                params.lut_size = lref.size as f32;
                params.dom_min_r = lref.domain_min[0];
                params.dom_min_g = lref.domain_min[1];
                params.dom_min_b = lref.domain_min[2];
                params.dom_max_r = lref.domain_max[0];
                params.dom_max_g = lref.domain_max[1];
                params.dom_max_b = lref.domain_max[2];
                luts.get_or_upload(
                    &self.ctx.device,
                    &self.ctx.queue,
                    lref.content_hash,
                    lref.size,
                    lref.data,
                )
            } else {
                luts.dummy_texture(&self.ctx.device)
            };
            let samp = luts.linear_sampler(&self.ctx.device).clone();
            (tex, samp)
        };
        let lut_v = lut_tex.create_view(&wgpu::TextureViewDescriptor::default());

        let ubuf = self
            .ctx
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("film_stock_u"),
                contents: bytemuck::bytes_of(&params),
                usage: wgpu::BufferUsages::UNIFORM,
            });
        let bg = self.ctx.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("film_stock_bg"),
            layout: &pipe.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: ubuf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&src_v),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&scratch_a_v),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(&lut_v),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::Sampler(&lut_sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: wgpu::BindingResource::TextureView(&dst_v),
                },
            ],
        });
        {
            let mut pass = self
                .encoder
                .begin_compute_pass(&wgpu::ComputePassDescriptor {
                    label: Some("film_stock"),
                    timestamp_writes: None,
                });
            pass.set_pipeline(&pipe);
            pass.set_bind_group(0, &bg, &[]);
            pass.dispatch_workgroups(workgroups_16(self.width), workgroups_16(self.height), 1);
        }
        self.swap();
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub fn run_anamorphic_lens(
        &mut self,
        flare_intensity: f32,
        flare_threshold: f32,
        flare_tint_mode: u32,
        pro_mist: f32,
        tilt_shift: f32,
        focus_y: f32,
        iris_open: f32,
        spatial_scale: f32,
    ) -> Result<(), String> {
        let flare = flare_intensity.clamp(0.0, 1.5);
        let mist = pro_mist.clamp(0.0, 1.0);
        let ts = tilt_shift.clamp(0.0, 1.0);
        let iris = iris_open.clamp(0.0, 1.0);
        if flare <= 1e-4 && mist <= 1e-4 && ts <= 1e-4 && iris >= 0.999 {
            return Ok(());
        }

        let pipe = self.get_or_create_pipeline_with_common(
            "cinema_anamorphic",
            ANAMORPHIC_WGSL,
            "main",
        )?;

        let s = spatial_scale.max(0.05);
        let wf = self.width.max(1) as f32;
        let hf = self.height.max(1) as f32;
        let min_d = wf.min(hf);
        let corner_rx = wf / min_d;
        let corner_ry = hf / min_d;
        let iris_max_open = (corner_rx * corner_rx + corner_ry * corner_ry).sqrt() + 0.03;

        let src_v = self
            .src_tex()
            .create_view(&wgpu::TextureViewDescriptor::default());
        let dst_v = self
            .dst_tex()
            .create_view(&wgpu::TextureViewDescriptor::default());
        let sa_v = self
            .scratch_a()
            .create_view(&wgpu::TextureViewDescriptor::default());
        let sb_v = self
            .scratch_b()
            .create_view(&wgpu::TextureViewDescriptor::default());
        let sc_v = self
            .scratch_c()
            .create_view(&wgpu::TextureViewDescriptor::default());
        let sd_v = self
            .scratch_d()
            .create_view(&wgpu::TextureViewDescriptor::default());

        let mut flags = 0u32;

        if ts > 1e-4 {
            flags |= 1;
            let rx = (3.5 * ts * s).round().clamp(1.0, 24.0) as u32;
            let ry = (7.5 * ts * s).round().clamp(2.0, 44.0) as u32;
            self.dispatch_blur_views(
                &src_v,
                &sc_v,
                BlurParams {
                    width: self.width,
                    height: self.height,
                    mode: 6,
                    radius: 0,
                    sigma: 0.0,
                    threshold: 0.0,
                    soft_knee: 0.0,
                    gain: 1.0,
                },
                "anamorphic_ts_premul",
            )?;
            self.run_anisotropic_box_blur(&sc_v, &sa_v, &sc_v, rx, ry)?;
            self.dispatch_blur_views(
                &sc_v,
                &sa_v,
                BlurParams {
                    width: self.width,
                    height: self.height,
                    mode: 7,
                    radius: 0,
                    sigma: 0.0,
                    threshold: 0.0,
                    soft_knee: 0.0,
                    gain: 1.0,
                },
                "anamorphic_ts_norm",
            )?;
            self.dispatch_blur_views(
                &sa_v,
                &sc_v,
                BlurParams {
                    width: self.width,
                    height: self.height,
                    mode: 4,
                    radius: 0,
                    sigma: 0.0,
                    threshold: 0.0,
                    soft_knee: 0.0,
                    gain: 1.0,
                },
                "anamorphic_ts_store",
            )?;
        }

        if mist > 1e-4 {
            flags |= 2;
            let r = (10.0 * s).round().clamp(2.0, 42.0) as u32;
            self.dispatch_blur_views(
                &src_v,
                &sd_v,
                BlurParams {
                    width: self.width,
                    height: self.height,
                    mode: 2,
                    radius: 0,
                    sigma: 0.0,
                    threshold: 0.48,
                    soft_knee: 0.94,
                    gain: 1.0,
                },
                "anamorphic_mist_extract",
            )?;
            self.run_anisotropic_box_blur(&sd_v, &sa_v, &sd_v, r, r)?;
        }

        if flare > 1e-4 {
            flags |= 4;
            let local_r = (18.0 * s).round().clamp(4.0, 56.0) as u32;
            self.dispatch_blur_views(
                &src_v,
                &sb_v,
                BlurParams {
                    width: self.width,
                    height: self.height,
                    mode: 6,
                    radius: 0,
                    sigma: 0.0,
                    threshold: 0.0,
                    soft_knee: 0.0,
                    gain: 1.0,
                },
                "anamorphic_floor_premul",
            )?;
            self.run_anisotropic_box_blur(&sb_v, &sa_v, &sb_v, local_r, local_r)?;

            let p_extract = AnamorphicUniform {
                width: self.width,
                height: self.height,
                pass_mode: 0,
                flare_tint_mode,
                flare,
                flare_thresh: flare_threshold,
                mist,
                ts,
                focus_y: focus_y.clamp(0.0, 1.0),
                iris,
                iris_max_open,
                flags,
            };
            let ub0 = self
                .ctx
                .device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("anamorphic_extract_u"),
                    contents: bytemuck::bytes_of(&p_extract),
                    usage: wgpu::BufferUsages::UNIFORM,
                });
            let bg0 = self.ctx.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("anamorphic_extract_bg"),
                layout: &pipe.get_bind_group_layout(0),
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: ub0.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(&src_v),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::TextureView(&sb_v),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: wgpu::BindingResource::TextureView(&sd_v),
                    },
                    wgpu::BindGroupEntry {
                        binding: 4,
                        resource: wgpu::BindingResource::TextureView(&sc_v),
                    },
                    wgpu::BindGroupEntry {
                        binding: 5,
                        resource: wgpu::BindingResource::TextureView(&dst_v),
                    },
                ],
            });
            {
                let mut pass = self
                    .encoder
                    .begin_compute_pass(&wgpu::ComputePassDescriptor {
                        label: Some("anamorphic_extract"),
                        timestamp_writes: None,
                    });
                pass.set_pipeline(&pipe);
                pass.set_bind_group(0, &bg0, &[]);
                pass.dispatch_workgroups(workgroups_16(self.width), workgroups_16(self.height), 1);
            }

            let rx_core = (18.0 * s).round().clamp(4.0, 64.0) as u32;
            let rx_wide = (68.0 * s).round().clamp(10.0, 220.0) as u32;
            let ry = (1.5 * s).round().clamp(1.0, 6.0) as u32;
            self.run_anisotropic_box_blur(&dst_v, &sa_v, &sb_v, rx_core, ry)?;
            self.run_anisotropic_box_blur(&dst_v, &sa_v, &dst_v, rx_wide, ry)?;

            let p_comb = AnamorphicUniform {
                pass_mode: 1,
                ..p_extract
            };
            let ub1 = self
                .ctx
                .device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("anamorphic_comb_u"),
                    contents: bytemuck::bytes_of(&p_comb),
                    usage: wgpu::BufferUsages::UNIFORM,
                });
            let bg1 = self.ctx.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("anamorphic_comb_bg"),
                layout: &pipe.get_bind_group_layout(0),
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: ub1.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(&src_v),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::TextureView(&sb_v),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: wgpu::BindingResource::TextureView(&dst_v),
                    },
                    wgpu::BindGroupEntry {
                        binding: 4,
                        resource: wgpu::BindingResource::TextureView(&sc_v),
                    },
                    wgpu::BindGroupEntry {
                        binding: 5,
                        resource: wgpu::BindingResource::TextureView(&sa_v),
                    },
                ],
            });
            {
                let mut pass = self
                    .encoder
                    .begin_compute_pass(&wgpu::ComputePassDescriptor {
                        label: Some("anamorphic_combine"),
                        timestamp_writes: None,
                    });
                pass.set_pipeline(&pipe);
                pass.set_bind_group(0, &bg1, &[]);
                pass.dispatch_workgroups(workgroups_16(self.width), workgroups_16(self.height), 1);
            }
            self.dispatch_blur_views(
                &sa_v,
                &sb_v,
                BlurParams {
                    width: self.width,
                    height: self.height,
                    mode: 4,
                    radius: 0,
                    sigma: 0.0,
                    threshold: 0.0,
                    soft_knee: 0.0,
                    gain: 1.0,
                },
                "anamorphic_flare_store",
            )?;
        }

        let p_final = AnamorphicUniform {
            width: self.width,
            height: self.height,
            pass_mode: 2,
            flare_tint_mode,
            flare,
            flare_thresh: flare_threshold,
            mist,
            ts,
            focus_y: focus_y.clamp(0.0, 1.0),
            iris,
            iris_max_open,
            flags,
        };
        let ubf = self
            .ctx
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("anamorphic_final_u"),
                contents: bytemuck::bytes_of(&p_final),
                usage: wgpu::BufferUsages::UNIFORM,
            });
        let bgf = self.ctx.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("anamorphic_final_bg"),
            layout: &pipe.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: ubf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&src_v),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&sc_v),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(&sd_v),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::TextureView(&sb_v),
                },
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: wgpu::BindingResource::TextureView(&dst_v),
                },
            ],
        });
        {
            let mut pass = self
                .encoder
                .begin_compute_pass(&wgpu::ComputePassDescriptor {
                    label: Some("anamorphic_final"),
                    timestamp_writes: None,
                });
            pass.set_pipeline(&pipe);
            pass.set_bind_group(0, &bgf, &[]);
            pass.dispatch_workgroups(workgroups_16(self.width), workgroups_16(self.height), 1);
        }
        self.swap();
        Ok(())
    }

    pub fn run_noir_atmosphere(&mut self, mut params: NoirUniform) -> Result<(), String> {
        params.width = self.width;
        params.height = self.height;
        if params.inten <= 1e-4 {
            return Ok(());
        }
        let pipe = self.get_or_create_pipeline_with_common(
            "cinema_noir_atmosphere",
            NOIR_WGSL,
            "main",
        )?;

        let src_v = self
            .src_tex()
            .create_view(&wgpu::TextureViewDescriptor::default());
        let dst_v = self
            .dst_tex()
            .create_view(&wgpu::TextureViewDescriptor::default());
        let sa_v = self
            .scratch_a()
            .create_view(&wgpu::TextureViewDescriptor::default());
        let sb_v = self
            .scratch_b()
            .create_view(&wgpu::TextureViewDescriptor::default());
        let sc_v = self
            .scratch_c()
            .create_view(&wgpu::TextureViewDescriptor::default());

        if params.mode == 2 {
            self.dispatch_blur_views(
                &src_v,
                &sc_v,
                BlurParams {
                    width: self.width,
                    height: self.height,
                    mode: 2,
                    radius: 0,
                    sigma: 0.0,
                    threshold: 0.45,
                    soft_knee: 0.88,
                    gain: 1.0,
                },
                "noir_pillar_extract",
            )?;
            let rx = (2.0 * params.s).round().clamp(1.0, 16.0) as u32;
            let ry_core = ((16.0 * params.sc).clamp(4.0, 64.0) * params.s).round().max(2.0) as u32;
            let ry_tall = ((64.0 * params.sc).clamp(8.0, 160.0) * params.s).round().max(4.0) as u32;
            self.run_anisotropic_box_blur(&sc_v, &sa_v, &sb_v, rx, ry_core)?;
            self.run_anisotropic_box_blur(&sc_v, &sa_v, &sc_v, rx, ry_tall)?;
            let comb_p = NoirUniform { mode: 10, ..params };
            let ub_c = self
                .ctx
                .device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("noir_pillar_comb_u"),
                    contents: bytemuck::bytes_of(&comb_p),
                    usage: wgpu::BufferUsages::UNIFORM,
                });
            let bg_c = self.ctx.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("noir_pillar_comb_bg"),
                layout: &pipe.get_bind_group_layout(0),
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: ub_c.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(&sb_v),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::TextureView(&sc_v),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: wgpu::BindingResource::TextureView(&sa_v),
                    },
                ],
            });
            let mut pass = self
                .encoder
                .begin_compute_pass(&wgpu::ComputePassDescriptor {
                    label: Some("noir_pillar_combine"),
                    timestamp_writes: None,
                });
            pass.set_pipeline(&pipe);
            pass.set_bind_group(0, &bg_c, &[]);
            pass.dispatch_workgroups(workgroups_16(self.width), workgroups_16(self.height), 1);
        } else if params.mode == 3 {
            let rad = ((7.5 * (0.45 + 0.55 * params.inten) * params.s).round() as u32).clamp(2, 32);
            self.dispatch_blur_views(
                &src_v,
                &sb_v,
                BlurParams {
                    width: self.width,
                    height: self.height,
                    mode: 6,
                    radius: 0,
                    sigma: 0.0,
                    threshold: 0.0,
                    soft_knee: 0.0,
                    gain: 1.0,
                },
                "noir_rain_premul",
            )?;
            self.run_anisotropic_box_blur(&sb_v, &sc_v, &sb_v, rad, rad)?;
            self.dispatch_blur_views(
                &sb_v,
                &sa_v,
                BlurParams {
                    width: self.width,
                    height: self.height,
                    mode: 7,
                    radius: 0,
                    sigma: 0.0,
                    threshold: 0.0,
                    soft_knee: 0.0,
                    gain: 1.0,
                },
                "noir_rain_norm",
            )?;
        }

        let ubuf = self
            .ctx
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("noir_u"),
                contents: bytemuck::bytes_of(&params),
                usage: wgpu::BufferUsages::UNIFORM,
            });
        let bg = self.ctx.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("noir_bg"),
            layout: &pipe.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: ubuf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&src_v),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&sa_v),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(&dst_v),
                },
            ],
        });
        {
            let mut pass = self
                .encoder
                .begin_compute_pass(&wgpu::ComputePassDescriptor {
                    label: Some("noir_atmosphere"),
                    timestamp_writes: None,
                });
            pass.set_pipeline(&pipe);
            pass.set_bind_group(0, &bg, &[]);
            pass.dispatch_workgroups(workgroups_16(self.width), workgroups_16(self.height), 1);
        }
        self.swap();
        Ok(())
    }

    pub fn run_heat_fracture(&mut self, mut params: HeatFractureUniform) -> Result<(), String> {
        params.width = self.width;
        params.height = self.height;
        if params.amt <= 1e-4 {
            return Ok(());
        }
        let pipe = self.get_or_create_pipeline_with_common(
            "cinema_heat_fracture",
            HEAT_FRACTURE_WGSL,
            "main",
        )?;
        let ubuf = self
            .ctx
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("heat_fracture_u"),
                contents: bytemuck::bytes_of(&params),
                usage: wgpu::BufferUsages::UNIFORM,
            });
        self.dispatch_1to1(&pipe, &ubuf, "heat_fracture");
        Ok(())
    }

    pub fn run_display_optics(&mut self, mut params: DisplayOpticsUniform) -> Result<(), String> {
        params.width = self.width;
        params.height = self.height;
        if params.intensity <= 1e-4 {
            return Ok(());
        }
        let pipe = self.get_or_create_pipeline_with_common(
            "cinema_display_optics",
            DISPLAY_OPTICS_WGSL,
            "main",
        )?;
        let ubuf = self
            .ctx
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("display_optics_u"),
                contents: bytemuck::bytes_of(&params),
                usage: wgpu::BufferUsages::UNIFORM,
            });
        self.dispatch_1to1(&pipe, &ubuf, "display_optics");
        Ok(())
    }
}
