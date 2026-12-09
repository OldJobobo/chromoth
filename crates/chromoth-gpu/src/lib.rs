pub mod analog_synth;
pub mod cinema;
pub mod device;
pub mod dither;
pub mod generators;
pub mod passes;
pub mod pool;
pub mod post_fx;
pub mod surface;
pub mod temporal_pool;
pub mod wear_optics;

pub use analog_synth::{
    AnalogChainUniform, CrtMonitorUniform, ScanProcessorUniform, SignalFaultsUniform,
};
pub use cinema::{
    CameraWarpUniform, DisplayOpticsUniform, FilmStockLutRef, FilmStockUniform,
    HeatFractureUniform, NoirUniform,
};
pub use device::{GpuAdapterInfo, GpuContext};
pub use dither::ParallelDitherUniform;
pub use generators::GeneratorUniform;
pub use passes::{workgroups_16, BlurParams, GpuBatch, COMMON_HELPERS_WGSL};
pub use post_fx::{BasicFxUniform, FeedbackUniform, NtscUniform};
pub use surface::SurfacePackUniform;
pub use wear_optics::PrintWearUniform;

pub fn probe_gpu_adapter() -> GpuAdapterInfo {
    GpuContext::probe_info()
}

pub fn clear_gpu_pools() {
    if let Ok(ctx) = GpuContext::try_get() {
        ctx.clear_pools();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gpu_roundtrip_rgba8_upload_and_readback_is_exact_when_adapter_present() {
        let Ok(ctx) = GpuContext::try_get() else {
            eprintln!("Skipping GPU roundtrip test: no hardware Vulkan adapter available");
            return;
        };
        let w = 256u32;
        let h = 256u32;
        let mut src = vec![0u8; (w * h * 4) as usize];
        for y in 0..h {
            for x in 0..w {
                let idx = ((y * w + x) * 4) as usize;
                src[idx] = (x & 0xFF) as u8;
                src[idx + 1] = (y & 0xFF) as u8;
                src[idx + 2] = ((x ^ y) & 0xFF) as u8;
                src[idx + 3] = if (x + y) % 5 == 0 { 128 } else { 255 };
            }
        }
        let batch = GpuBatch::begin(ctx, w, h, &src).unwrap();
        let mut dst = vec![0u8; src.len()];
        batch.finish_readback(&mut dst).unwrap();
        let max_diff = src
            .iter()
            .zip(dst.iter())
            .map(|(&a, &b)| a.abs_diff(b))
            .max()
            .unwrap_or(0);
        assert!(
            max_diff <= 1,
            "expected bit-exact/1-LSB RGBA8 roundtrip via Rgba16Float, got max_diff={max_diff}"
        );
    }
}
