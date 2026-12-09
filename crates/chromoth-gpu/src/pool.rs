use std::collections::HashMap;
use std::sync::Arc;

pub struct TexturePool {
    width: u32,
    height: u32,
    pub ping: Option<wgpu::Texture>,
    pub pong: Option<wgpu::Texture>,
    pub scratch_a: Option<wgpu::Texture>,
    pub scratch_b: Option<wgpu::Texture>,
    pub scratch_c: Option<wgpu::Texture>,
    pub scratch_d: Option<wgpu::Texture>,
    pub source_tex: Option<wgpu::Texture>,
    pub io_storage_buf: Option<wgpu::Buffer>,
    pub readback_buf: Option<wgpu::Buffer>,
    pub buf_bytes: u64,
}

impl TexturePool {
    pub fn new() -> Self {
        Self {
            width: 0,
            height: 0,
            ping: None,
            pong: None,
            scratch_a: None,
            scratch_b: None,
            scratch_c: None,
            scratch_d: None,
            source_tex: None,
            io_storage_buf: None,
            readback_buf: None,
            buf_bytes: 0,
        }
    }

    pub fn clear(&mut self) {
        self.width = 0;
        self.height = 0;
        self.ping = None;
        self.pong = None;
        self.scratch_a = None;
        self.scratch_b = None;
        self.scratch_c = None;
        self.scratch_d = None;
        self.source_tex = None;
        self.io_storage_buf = None;
        self.readback_buf = None;
        self.buf_bytes = 0;
    }

    pub fn ensure(&mut self, device: &wgpu::Device, width: u32, height: u32) {
        let needed_bytes = (width as u64) * (height as u64) * 4;
        if self.width != width || self.height != height || self.ping.is_none() {
            let make_hdr = |label: &'static str| {
                device.create_texture(&wgpu::TextureDescriptor {
                    label: Some(label),
                    size: wgpu::Extent3d {
                        width,
                        height,
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: wgpu::TextureFormat::Rgba16Float,
                    usage: wgpu::TextureUsages::TEXTURE_BINDING
                        | wgpu::TextureUsages::STORAGE_BINDING
                        | wgpu::TextureUsages::COPY_SRC
                        | wgpu::TextureUsages::COPY_DST,
                    view_formats: &[],
                })
            };
            self.ping = Some(make_hdr("chromoth-ping"));
            self.pong = Some(make_hdr("chromoth-pong"));
            self.scratch_a = Some(make_hdr("chromoth-scratch-a"));
            self.scratch_b = Some(make_hdr("chromoth-scratch-b"));
            self.scratch_c = Some(make_hdr("chromoth-scratch-c"));
            self.scratch_d = Some(make_hdr("chromoth-scratch-d"));
            self.source_tex = Some(make_hdr("chromoth-source-hdr"));
            self.width = width;
            self.height = height;
        }

        if self.buf_bytes < needed_bytes || self.io_storage_buf.is_none() {
            let alloc = needed_bytes.max(256);
            self.io_storage_buf = Some(device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("chromoth-io-storage"),
                size: alloc,
                usage: wgpu::BufferUsages::STORAGE
                    | wgpu::BufferUsages::COPY_SRC
                    | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }));
            self.readback_buf = Some(device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("chromoth-readback-staging"),
                size: alloc,
                usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }));
            self.buf_bytes = alloc;
        }
    }
}

pub struct Lut3DCache {
    entries: HashMap<u64, Arc<wgpu::Texture>>,
    sampler: Option<wgpu::Sampler>,
    dummy: Option<Arc<wgpu::Texture>>,
}

impl Lut3DCache {
    pub fn new() -> Self {
        Self {
            entries: HashMap::new(),
            sampler: None,
            dummy: None,
        }
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.dummy = None;
    }

    pub fn dummy_texture(&mut self, device: &wgpu::Device) -> Arc<wgpu::Texture> {
        if let Some(d) = self.dummy.as_ref() {
            return Arc::clone(d);
        }
        let tex = Arc::new(device.create_texture(&wgpu::TextureDescriptor {
            label: Some("chromoth-lut3d-dummy"),
            size: wgpu::Extent3d {
                width: 2,
                height: 2,
                depth_or_array_layers: 2,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D3,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        }));
        self.dummy = Some(Arc::clone(&tex));
        tex
    }

    pub fn linear_sampler(&mut self, device: &wgpu::Device) -> &wgpu::Sampler {
        self.sampler.get_or_insert_with(|| {
            device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("chromoth-lut3d-sampler"),
                address_mode_u: wgpu::AddressMode::ClampToEdge,
                address_mode_v: wgpu::AddressMode::ClampToEdge,
                address_mode_w: wgpu::AddressMode::ClampToEdge,
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                mipmap_filter: wgpu::FilterMode::Nearest,
                ..Default::default()
            })
        })
    }

    pub fn get_or_upload(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        content_hash: u64,
        size: u32,
        rgb_triples: &[[f32; 3]],
    ) -> Arc<wgpu::Texture> {
        if let Some(existing) = self.entries.get(&content_hash) {
            return Arc::clone(existing);
        }
        if self.entries.len() >= 16
            && let Some(first_key) = self.entries.keys().next().copied()
        {
            self.entries.remove(&first_key);
        }
        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("chromoth-cube-lut-3d"),
            size: wgpu::Extent3d {
                width: size,
                height: size,
                depth_or_array_layers: size,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D3,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let mut rgba = Vec::with_capacity(rgb_triples.len() * 4);
        for &[r, g, b] in rgb_triples {
            rgba.push((r.clamp(0.0, 1.0) * 255.0).round() as u8);
            rgba.push((g.clamp(0.0, 1.0) * 255.0).round() as u8);
            rgba.push((b.clamp(0.0, 1.0) * 255.0).round() as u8);
            rgba.push(255);
        }
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &rgba,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(size * 4),
                rows_per_image: Some(size),
            },
            wgpu::Extent3d {
                width: size,
                height: size,
                depth_or_array_layers: size,
            },
        );
        let arc = Arc::new(tex);
        self.entries.insert(content_hash, Arc::clone(&arc));
        arc
    }
}

pub struct PipelineCache {
    pub compute: HashMap<&'static str, Arc<wgpu::ComputePipeline>>,
}

impl PipelineCache {
    pub fn new() -> Self {
        Self {
            compute: HashMap::new(),
        }
    }

    pub fn get_or_create(
        &mut self,
        key: &'static str,
        build: impl FnOnce() -> wgpu::ComputePipeline,
    ) -> Arc<wgpu::ComputePipeline> {
        Arc::clone(
            self.compute
                .entry(key)
                .or_insert_with(|| Arc::new(build())),
        )
    }
}

impl Default for TexturePool {
    fn default() -> Self {
        Self::new()
    }
}

impl Default for Lut3DCache {
    fn default() -> Self {
        Self::new()
    }
}

impl Default for PipelineCache {
    fn default() -> Self {
        Self::new()
    }
}
