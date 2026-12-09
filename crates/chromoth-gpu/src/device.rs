use std::sync::{Mutex, OnceLock};

use serde::{Deserialize, Serialize};

use crate::pool::{Lut3DCache, PipelineCache, TexturePool};
use crate::temporal_pool::TemporalPool;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GpuAdapterInfo {
    pub available: bool,
    pub name: String,
    pub backend: String,
    pub device_type: String,
    pub driver: String,
    pub driver_info: String,
    pub max_texture_dimension_2d: u32,
    pub max_storage_buffer_binding_size: u32,
    pub error: Option<String>,
}

impl GpuAdapterInfo {
    pub fn unavailable(reason: impl Into<String>) -> Self {
        Self {
            available: false,
            name: "None (CPU Reference)".into(),
            backend: "cpu".into(),
            device_type: "Cpu".into(),
            driver: String::new(),
            driver_info: String::new(),
            max_texture_dimension_2d: 0,
            max_storage_buffer_binding_size: 0,
            error: Some(reason.into()),
        }
    }
}

pub struct GpuContext {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub info: GpuAdapterInfo,
    pub pool: Mutex<TexturePool>,
    pub temporal: Mutex<TemporalPool>,
    pub luts: Mutex<Lut3DCache>,
    pub pipelines: Mutex<PipelineCache>,
}

static GPU_CONTEXT: OnceLock<Result<GpuContext, String>> = OnceLock::new();

impl GpuContext {
    pub fn try_get() -> Result<&'static Self, String> {
        GPU_CONTEXT
            .get_or_init(Self::init_uncached)
            .as_ref()
            .map_err(|e| e.clone())
    }

    pub fn probe_info() -> GpuAdapterInfo {
        match Self::try_get() {
            Ok(ctx) => ctx.info.clone(),
            Err(err) => GpuAdapterInfo::unavailable(err),
        }
    }

    pub fn clear_pools(&self) {
        if let Ok(mut pool) = self.pool.lock() {
            pool.clear();
        }
        if let Ok(mut temp) = self.temporal.lock() {
            temp.clear();
        }
        if let Ok(mut luts) = self.luts.lock() {
            luts.clear();
        }
    }

    pub fn supports_dimensions(&self, width: u32, height: u32) -> bool {
        if width == 0 || height == 0 {
            return false;
        }
        let max_dim = self.info.max_texture_dimension_2d;
        if width > max_dim || height > max_dim {
            return false;
        }
        let Some(bytes) = (width as u64)
            .checked_mul(height as u64)
            .and_then(|px| px.checked_mul(4))
        else {
            return false;
        };
        bytes <= self.info.max_storage_buffer_binding_size as u64
    }

    fn init_uncached() -> Result<Self, String> {
        let backends = wgpu::Backends::VULKAN | wgpu::Backends::METAL | wgpu::Backends::DX12;
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
            backends,
            ..Default::default()
        });

        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: None,
            force_fallback_adapter: false,
        }))
        .map_err(|e| format!("No compatible hardware GPU adapter found: {e}"))?;

        let raw_info = adapter.get_info();
        if raw_info.device_type == wgpu::DeviceType::Cpu {
            return Err(format!(
                "Skipping software GPU adapter '{}' in favor of native CPU Rayon backend",
                raw_info.name
            ));
        }

        let adapter_limits = adapter.limits();
        let required_limits = wgpu::Limits {
            max_texture_dimension_2d: adapter_limits.max_texture_dimension_2d.min(16384),
            max_storage_buffer_binding_size: adapter_limits
                .max_storage_buffer_binding_size
                .min(256 * 1024 * 1024),
            max_buffer_size: adapter_limits.max_buffer_size.min(512 * 1024 * 1024),
            ..wgpu::Limits::default()
        };

        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("chromoth-gpu-device"),
            required_features: wgpu::Features::empty(),
            required_limits,
            memory_hints: wgpu::MemoryHints::Performance,
            trace: wgpu::Trace::Off,
        }))
        .map_err(|e| format!("Failed creating wgpu device on '{}': {e}", raw_info.name))?;

        let limits = device.limits();
        let info = GpuAdapterInfo {
            available: true,
            name: raw_info.name.clone(),
            backend: format!("{:?}", raw_info.backend),
            device_type: format!("{:?}", raw_info.device_type),
            driver: raw_info.driver.clone(),
            driver_info: raw_info.driver_info.clone(),
            max_texture_dimension_2d: limits.max_texture_dimension_2d,
            max_storage_buffer_binding_size: limits.max_storage_buffer_binding_size,
            error: None,
        };

        Ok(Self {
            device,
            queue,
            info,
            pool: Mutex::new(TexturePool::new()),
            temporal: Mutex::new(TemporalPool::new()),
            luts: Mutex::new(Lut3DCache::new()),
            pipelines: Mutex::new(PipelineCache::new()),
        })
    }
}
