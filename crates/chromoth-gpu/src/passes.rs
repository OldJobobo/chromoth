use bytemuck::{Pod, Zeroable};
use wgpu::util::DeviceExt;

use crate::device::GpuContext;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct IoParams {
    width: u32,
    height: u32,
    mix_amount: f32,
    _pad: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct BlurParams {
    pub width: u32,
    pub height: u32,
    pub mode: u32,
    pub radius: u32,
    pub sigma: f32,
    pub threshold: f32,
    pub soft_knee: f32,
    pub gain: f32,
}

const UNPACK_WGSL: &str = include_str!("shaders/unpack_rgba8.wgsl");
const PACK_WGSL: &str = include_str!("shaders/pack_rgba8.wgsl");
const MIX_WGSL: &str = include_str!("shaders/mix_textures.wgsl");
const BLUR_WGSL: &str = include_str!("shaders/blur_separable.wgsl");
pub const COMMON_HELPERS_WGSL: &str = include_str!("shaders/common_helpers.wgsl");

#[inline]
pub fn workgroups_16(dim: u32) -> u32 {
    dim.div_ceil(16)
}

pub struct GpuBatch<'a> {
    pub ctx: &'a GpuContext,
    pub width: u32,
    pub height: u32,
    pool_guard: std::sync::MutexGuard<'a, crate::pool::TexturePool>,
    active_is_pong: bool,
    pub encoder: wgpu::CommandEncoder,
}

impl<'a> GpuBatch<'a> {
    pub fn begin(ctx: &'a GpuContext, width: u32, height: u32, rgba: &[u8]) -> Result<Self, String> {
        let expected = (width as usize)
            .checked_mul(height as usize)
            .and_then(|px| px.checked_mul(4))
            .ok_or_else(|| "GPU frame dimensions overflow".to_string())?;
        if rgba.len() != expected {
            return Err(format!(
                "GPU upload buffer mismatch: expected {expected} bytes, got {}",
                rgba.len()
            ));
        }
        if !ctx.supports_dimensions(width, height) {
            return Err(format!(
                "Frame {width}x{height} exceeds GPU limits (max_dim={})",
                ctx.info.max_texture_dimension_2d
            ));
        }

        let mut pool_guard = ctx
            .pool
            .lock()
            .map_err(|_| "GPU texture pool lock poisoned".to_string())?;
        pool_guard.ensure(&ctx.device, width, height);

        let io_buf = pool_guard.io_storage_buf.as_ref().unwrap();
        ctx.queue.write_buffer(io_buf, 0, rgba);

        let mut encoder = ctx
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("chromoth-gpu-batch"),
            });

        let unpack_pipe = {
            let mut cache = ctx
                .pipelines
                .lock()
                .map_err(|_| "GPU pipeline cache poisoned".to_string())?;
            cache.get_or_create("io_unpack_rgba8", || {
                let module = ctx
                    .device
                    .create_shader_module(wgpu::ShaderModuleDescriptor {
                        label: Some("unpack_rgba8.wgsl"),
                        source: wgpu::ShaderSource::Wgsl(UNPACK_WGSL.into()),
                    });
                ctx.device
                    .create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                        label: Some("unpack_rgba8_pipeline"),
                        layout: None,
                        module: &module,
                        entry_point: Some("unpack_rgba8_to_hdr"),
                        compilation_options: Default::default(),
                        cache: None,
                    })
            })
        };

        let io_uniform = ctx
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("unpack_params"),
                contents: bytemuck::bytes_of(&IoParams {
                    width,
                    height,
                    mix_amount: 1.0,
                    _pad: 0,
                }),
                usage: wgpu::BufferUsages::UNIFORM,
            });
        let ping_view = pool_guard
            .ping
            .as_ref()
            .unwrap()
            .create_view(&wgpu::TextureViewDescriptor::default());
        let bg = ctx.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("unpack_bg"),
            layout: &unpack_pipe.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: io_uniform.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: io_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&ping_view),
                },
            ],
        });
        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("unpack_rgba8"),
                timestamp_writes: None,
            });
            pass.set_pipeline(&unpack_pipe);
            pass.set_bind_group(0, &bg, &[]);
            pass.dispatch_workgroups(workgroups_16(width), workgroups_16(height), 1);
        }

        Ok(Self {
            ctx,
            width,
            height,
            pool_guard,
            active_is_pong: false,
            encoder,
        })
    }

    pub fn begin_empty(ctx: &'a GpuContext, width: u32, height: u32) -> Result<Self, String> {
        if !ctx.supports_dimensions(width, height) {
            return Err(format!(
                "Frame {width}x{height} exceeds GPU limits (max_dim={})",
                ctx.info.max_texture_dimension_2d
            ));
        }
        let mut pool_guard = ctx
            .pool
            .lock()
            .map_err(|_| "GPU texture pool lock poisoned".to_string())?;
        pool_guard.ensure(&ctx.device, width, height);
        let encoder = ctx
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("chromoth-gpu-batch-empty"),
            });
        Ok(Self {
            ctx,
            width,
            height,
            pool_guard,
            active_is_pong: false,
            encoder,
        })
    }

    pub fn copy_active_to_texture(&mut self, dst: &wgpu::Texture) {
        let src = if self.active_is_pong {
            self.pool_guard.pong.as_ref().unwrap()
        } else {
            self.pool_guard.ping.as_ref().unwrap()
        };
        self.encoder.copy_texture_to_texture(
            src.as_image_copy(),
            dst.as_image_copy(),
            wgpu::Extent3d {
                width: self.width,
                height: self.height,
                depth_or_array_layers: 1,
            },
        );
    }

    pub fn upload_rgba8_to_scratch_d(&mut self, rgba: &[u8]) -> Result<(), String> {
        let expected = (self.width as usize) * (self.height as usize) * 4;
        if rgba.len() != expected {
            return Err(format!(
                "upload_rgba8_to_scratch_d mismatch: expected {expected}, got {}",
                rgba.len()
            ));
        }
        let unpack_pipe =
            self.get_or_create_pipeline("io_unpack_rgba8", UNPACK_WGSL, "unpack_rgba8_to_hdr")?;
        let tmp_buf = self
            .ctx
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("tmp_prev_rgba8"),
                contents: rgba,
                usage: wgpu::BufferUsages::STORAGE,
            });
        let io_uniform = self
            .ctx
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("unpack_prev_params"),
                contents: bytemuck::bytes_of(&IoParams {
                    width: self.width,
                    height: self.height,
                    mix_amount: 1.0,
                    _pad: 0,
                }),
                usage: wgpu::BufferUsages::UNIFORM,
            });
        let dst_v = self
            .scratch_d()
            .create_view(&wgpu::TextureViewDescriptor::default());
        let bg = self.ctx.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("unpack_prev_bg"),
            layout: &unpack_pipe.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: io_uniform.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: tmp_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&dst_v),
                },
            ],
        });
        let mut pass = self
            .encoder
            .begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("unpack_prev_rgba8"),
                timestamp_writes: None,
            });
        pass.set_pipeline(&unpack_pipe);
        pass.set_bind_group(0, &bg, &[]);
        pass.dispatch_workgroups(workgroups_16(self.width), workgroups_16(self.height), 1);
        Ok(())
    }

    pub fn src_tex(&self) -> &wgpu::Texture {
        if self.active_is_pong {
            self.pool_guard.pong.as_ref().unwrap()
        } else {
            self.pool_guard.ping.as_ref().unwrap()
        }
    }

    pub fn dst_tex(&self) -> &wgpu::Texture {
        if self.active_is_pong {
            self.pool_guard.ping.as_ref().unwrap()
        } else {
            self.pool_guard.pong.as_ref().unwrap()
        }
    }

    pub fn scratch_a(&self) -> &wgpu::Texture {
        self.pool_guard.scratch_a.as_ref().unwrap()
    }

    pub fn scratch_b(&self) -> &wgpu::Texture {
        self.pool_guard.scratch_b.as_ref().unwrap()
    }

    pub fn scratch_c(&self) -> &wgpu::Texture {
        self.pool_guard.scratch_c.as_ref().unwrap()
    }

    pub fn scratch_d(&self) -> &wgpu::Texture {
        self.pool_guard.scratch_d.as_ref().unwrap()
    }

    pub fn source_tex(&self) -> &wgpu::Texture {
        self.pool_guard.source_tex.as_ref().unwrap()
    }

    pub fn dispatch_blur_views(
        &mut self,
        src_view: &wgpu::TextureView,
        dst_view: &wgpu::TextureView,
        params: BlurParams,
        label: &'static str,
    ) -> Result<(), String> {
        let pipe = self.get_or_create_pipeline("common_blur_separable", BLUR_WGSL, "main")?;
        let ubuf = self
            .ctx
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(label),
                contents: bytemuck::bytes_of(&params),
                usage: wgpu::BufferUsages::UNIFORM,
            });
        let bg = self.ctx.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(label),
            layout: &pipe.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: ubuf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(src_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(dst_view),
                },
            ],
        });
        let mut pass = self
            .encoder
            .begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some(label),
                timestamp_writes: None,
            });
        pass.set_pipeline(&pipe);
        pass.set_bind_group(0, &bg, &[]);
        pass.dispatch_workgroups(workgroups_16(self.width), workgroups_16(self.height), 1);
        Ok(())
    }

    pub fn run_anisotropic_box_blur(
        &mut self,
        in_tex_v: &wgpu::TextureView,
        tmp_tex_v: &wgpu::TextureView,
        out_tex_v: &wgpu::TextureView,
        rx: u32,
        ry: u32,
    ) -> Result<(), String> {
        let w = self.width;
        let h = self.height;
        let rx = rx.min(512);
        let ry = ry.min(512);
        for iter in 0..2 {
            let cur_in = if iter == 0 { in_tex_v } else { out_tex_v };
            if rx > 0 && ry > 0 {
                self.dispatch_blur_views(
                    cur_in,
                    tmp_tex_v,
                    BlurParams {
                        width: w,
                        height: h,
                        mode: 4,
                        radius: rx,
                        sigma: 0.0,
                        threshold: 0.0,
                        soft_knee: 0.0,
                        gain: 1.0,
                    },
                    "aniso_box_h",
                )?;
                self.dispatch_blur_views(
                    tmp_tex_v,
                    out_tex_v,
                    BlurParams {
                        width: w,
                        height: h,
                        mode: 5,
                        radius: ry,
                        sigma: 0.0,
                        threshold: 0.0,
                        soft_knee: 0.0,
                        gain: 1.0,
                    },
                    "aniso_box_v",
                )?;
            } else if rx > 0 {
                self.dispatch_blur_views(
                    cur_in,
                    tmp_tex_v,
                    BlurParams {
                        width: w,
                        height: h,
                        mode: 4,
                        radius: rx,
                        sigma: 0.0,
                        threshold: 0.0,
                        soft_knee: 0.0,
                        gain: 1.0,
                    },
                    "aniso_box_h",
                )?;
                self.dispatch_blur_views(
                    tmp_tex_v,
                    out_tex_v,
                    BlurParams {
                        width: w,
                        height: h,
                        mode: 4,
                        radius: 0,
                        sigma: 0.0,
                        threshold: 0.0,
                        soft_knee: 0.0,
                        gain: 1.0,
                    },
                    "aniso_box_copy",
                )?;
            } else if ry > 0 {
                self.dispatch_blur_views(
                    cur_in,
                    tmp_tex_v,
                    BlurParams {
                        width: w,
                        height: h,
                        mode: 5,
                        radius: ry,
                        sigma: 0.0,
                        threshold: 0.0,
                        soft_knee: 0.0,
                        gain: 1.0,
                    },
                    "aniso_box_v",
                )?;
                self.dispatch_blur_views(
                    tmp_tex_v,
                    out_tex_v,
                    BlurParams {
                        width: w,
                        height: h,
                        mode: 5,
                        radius: 0,
                        sigma: 0.0,
                        threshold: 0.0,
                        soft_knee: 0.0,
                        gain: 1.0,
                    },
                    "aniso_box_copy",
                )?;
            }
        }
        Ok(())
    }

    pub fn swap(&mut self) {
        self.active_is_pong = !self.active_is_pong;
    }

    pub fn snapshot_active_to_source(&mut self) {
        let (src, dst) = if self.active_is_pong {
            (
                self.pool_guard.pong.as_ref().unwrap(),
                self.pool_guard.source_tex.as_ref().unwrap(),
            )
        } else {
            (
                self.pool_guard.ping.as_ref().unwrap(),
                self.pool_guard.source_tex.as_ref().unwrap(),
            )
        };
        self.encoder.copy_texture_to_texture(
            src.as_image_copy(),
            dst.as_image_copy(),
            wgpu::Extent3d {
                width: self.width,
                height: self.height,
                depth_or_array_layers: 1,
            },
        );
    }

    pub fn blend_active_with_source(&mut self, mix_amount: f32) -> Result<(), String> {
        let pipe = self.get_or_create_pipeline("io_mix_textures", MIX_WGSL, "mix_textures")?;
        let ubuf = self
            .ctx
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("mix_params"),
                contents: bytemuck::bytes_of(&IoParams {
                    width: self.width,
                    height: self.height,
                    mix_amount,
                    _pad: 0,
                }),
                usage: wgpu::BufferUsages::UNIFORM,
            });
        let dry_v = self
            .source_tex()
            .create_view(&wgpu::TextureViewDescriptor::default());
        let wet_v = self
            .src_tex()
            .create_view(&wgpu::TextureViewDescriptor::default());
        let dst_v = self
            .dst_tex()
            .create_view(&wgpu::TextureViewDescriptor::default());
        let bg = self.ctx.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("mix_bg"),
            layout: &pipe.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: ubuf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&dry_v),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&wet_v),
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
                    label: Some("mix_textures"),
                    timestamp_writes: None,
                });
            pass.set_pipeline(&pipe);
            pass.set_bind_group(0, &bg, &[]);
            pass.dispatch_workgroups(workgroups_16(self.width), workgroups_16(self.height), 1);
        }
        self.swap();
        Ok(())
    }

    pub fn run_blur_pass(&mut self, radius: u32, sigma: f32, bokeh_gain: Option<f32>) -> Result<(), String> {
        let pipe = self.get_or_create_pipeline("common_blur_separable", BLUR_WGSL, "main")?;
        if let Some(gain) = bokeh_gain {
            let ubuf = self
                .ctx
                .device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("bokeh_params"),
                    contents: bytemuck::bytes_of(&BlurParams {
                        width: self.width,
                        height: self.height,
                        mode: 3,
                        radius,
                        sigma,
                        threshold: 0.0,
                        soft_knee: 0.0,
                        gain,
                    }),
                    usage: wgpu::BufferUsages::UNIFORM,
                });
            self.dispatch_1to1(&pipe, &ubuf, "bokeh_disc");
            return Ok(());
        }
        let hbuf = self
            .ctx
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("blur_h_params"),
                contents: bytemuck::bytes_of(&BlurParams {
                    width: self.width,
                    height: self.height,
                    mode: 0,
                    radius,
                    sigma,
                    threshold: 0.0,
                    soft_knee: 0.0,
                    gain: 1.0,
                }),
                usage: wgpu::BufferUsages::UNIFORM,
            });
        self.dispatch_1to1(&pipe, &hbuf, "blur_h");
        let vbuf = self
            .ctx
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("blur_v_params"),
                contents: bytemuck::bytes_of(&BlurParams {
                    width: self.width,
                    height: self.height,
                    mode: 1,
                    radius,
                    sigma,
                    threshold: 0.0,
                    soft_knee: 0.0,
                    gain: 1.0,
                }),
                usage: wgpu::BufferUsages::UNIFORM,
            });
        self.dispatch_1to1(&pipe, &vbuf, "blur_v");
        Ok(())
    }

    pub fn get_or_create_pipeline(
        &self,
        key: &'static str,
        wgsl: &str,
        entry_point: &'static str,
    ) -> Result<std::sync::Arc<wgpu::ComputePipeline>, String> {
        let mut cache = self
            .ctx
            .pipelines
            .lock()
            .map_err(|_| "GPU pipeline cache poisoned".to_string())?;
        Ok(cache.get_or_create(key, || {
            let module = self
                .ctx
                .device
                .create_shader_module(wgpu::ShaderModuleDescriptor {
                    label: Some(key),
                    source: wgpu::ShaderSource::Wgsl(wgsl.into()),
                });
            self.ctx
                .device
                .create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                    label: Some(key),
                    layout: None,
                    module: &module,
                    entry_point: Some(entry_point),
                    compilation_options: Default::default(),
                    cache: None,
                })
        }))
    }

    pub fn get_or_create_pipeline_with_helpers(
        &self,
        key: &'static str,
        body_wgsl: &str,
        entry_point: &'static str,
    ) -> Result<std::sync::Arc<wgpu::ComputePipeline>, String> {
        self.get_or_create_pipeline_with_common(key, body_wgsl, entry_point)
    }

    pub fn get_or_create_pipeline_with_common(
        &self,
        key: &'static str,
        body_wgsl: &str,
        entry_point: &'static str,
    ) -> Result<std::sync::Arc<wgpu::ComputePipeline>, String> {
        let mut cache = self
            .ctx
            .pipelines
            .lock()
            .map_err(|_| "GPU pipeline cache poisoned".to_string())?;
        Ok(cache.get_or_create(key, || {
            let mut full = String::with_capacity(COMMON_HELPERS_WGSL.len() + body_wgsl.len() + 2);
            full.push_str(COMMON_HELPERS_WGSL);
            full.push('\n');
            full.push_str(body_wgsl);
            let module = self
                .ctx
                .device
                .create_shader_module(wgpu::ShaderModuleDescriptor {
                    label: Some(key),
                    source: wgpu::ShaderSource::Wgsl(full.into()),
                });
            self.ctx
                .device
                .create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                    label: Some(key),
                    layout: None,
                    module: &module,
                    entry_point: Some(entry_point),
                    compilation_options: Default::default(),
                    cache: None,
                })
        }))
    }

    pub fn dispatch_1to1(
        &mut self,
        pipe: &wgpu::ComputePipeline,
        uniform_buf: &wgpu::Buffer,
        label: &'static str,
    ) {
        let src_v = self
            .src_tex()
            .create_view(&wgpu::TextureViewDescriptor::default());
        let dst_v = self
            .dst_tex()
            .create_view(&wgpu::TextureViewDescriptor::default());
        let bg = self.ctx.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(label),
            layout: &pipe.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniform_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&src_v),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&dst_v),
                },
            ],
        });
        {
            let mut pass = self
                .encoder
                .begin_compute_pass(&wgpu::ComputePassDescriptor {
                    label: Some(label),
                    timestamp_writes: None,
                });
            pass.set_pipeline(pipe);
            pass.set_bind_group(0, &bg, &[]);
            pass.dispatch_workgroups(workgroups_16(self.width), workgroups_16(self.height), 1);
        }
        self.swap();
    }

    pub fn finish_readback(mut self, dst_rgba: &mut [u8]) -> Result<(), String> {
        let expected = (self.width as usize) * (self.height as usize) * 4;
        if dst_rgba.len() != expected {
            return Err(format!(
                "GPU readback slice mismatch: expected {expected} bytes, got {}",
                dst_rgba.len()
            ));
        }
        let pack_pipe = self.get_or_create_pipeline("io_pack_rgba8", PACK_WGSL, "pack_hdr_to_rgba8")?;
        let io_uniform = self
            .ctx
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("pack_params"),
                contents: bytemuck::bytes_of(&IoParams {
                    width: self.width,
                    height: self.height,
                    mix_amount: 1.0,
                    _pad: 0,
                }),
                usage: wgpu::BufferUsages::UNIFORM,
            });
        let src_view = self
            .src_tex()
            .create_view(&wgpu::TextureViewDescriptor::default());
        let io_buf = self.pool_guard.io_storage_buf.as_ref().unwrap();
        let readback_buf = self.pool_guard.readback_buf.as_ref().unwrap();
        let bg = self.ctx.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("pack_bg"),
            layout: &pack_pipe.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: io_uniform.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&src_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: io_buf.as_entire_binding(),
                },
            ],
        });
        {
            let mut pass = self
                .encoder
                .begin_compute_pass(&wgpu::ComputePassDescriptor {
                    label: Some("pack_rgba8"),
                    timestamp_writes: None,
                });
            pass.set_pipeline(&pack_pipe);
            pass.set_bind_group(0, &bg, &[]);
            pass.dispatch_workgroups(workgroups_16(self.width), workgroups_16(self.height), 1);
        }

        self.encoder
            .copy_buffer_to_buffer(io_buf, 0, readback_buf, 0, expected as u64);
        self.ctx.queue.submit(Some(self.encoder.finish()));

        let slice = readback_buf.slice(0..expected as u64);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |res| {
            let _ = tx.send(res);
        });
        self.ctx
            .device
            .poll(wgpu::PollType::Wait)
            .map_err(|e| format!("GPU poll failed: {e}"))?;
        rx.recv()
            .map_err(|_| "GPU readback channel closed".to_string())?
            .map_err(|e| format!("GPU readback map failed: {e}"))?;
        {
            let data = slice.get_mapped_range();
            dst_rgba.copy_from_slice(&data);
        }
        readback_buf.unmap();
        Ok(())
    }
}
