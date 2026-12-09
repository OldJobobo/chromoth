use bytemuck::{Pod, Zeroable};
use wgpu::util::DeviceExt;

use crate::passes::GpuBatch;

const OPTICS_SCUFF_WGSL: &str = include_str!("shaders/optics_scuff.wgsl");
const PRINT_WEAR_WGSL: &str = include_str!("shaders/print_wear.wgsl");

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct OpticsScuffUniform {
    width: u32,
    height: u32,
    op: u32,
    mode: u32,
    seed: u32,
    step_px: u32,
    _p0: u32,
    _p1: u32,
    f0: f32,
    f1: f32,
    f2: f32,
    f3: f32,
    f4: f32,
    f5: f32,
    f6: f32,
    f7: f32,
    f8: f32,
    f9: f32,
    f10: f32,
    f11: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct PrintWearUniform {
    pub width: u32,
    pub height: u32,
    pub mode: u32,
    pub seed: u32,
    pub amt: f32,
    pub sc: f32,
    pub warm: f32,
    pub ws_ox: f32,
    pub ws_oy: f32,
    pub fp1_x: f32,
    pub fp1_y: f32,
    pub fp1_s: f32,
    pub fp1_c: f32,
    pub fp2_x: f32,
    pub fp2_y: f32,
    pub fp2_s: f32,
    pub fp2_c: f32,
    pub _p0: f32,
    pub _p1: f32,
    pub _p2: f32,
    pub rings: [[f32; 4]; 11],
    pub ring_w: [[f32; 4]; 3],
}

impl<'a> GpuBatch<'a> {
    fn dispatch_optics_scuff(
        &mut self,
        u: OpticsScuffUniform,
        label: &'static str,
    ) -> Result<(), String> {
        let pipe = self.get_or_create_pipeline_with_helpers(
            "optics_scuff",
            OPTICS_SCUFF_WGSL,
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

    #[allow(clippy::too_many_arguments)]
    pub fn run_lenticular(
        &mut self,
        mode: u32,
        pitch: f32,
        refraction: f32,
        angle: f32,
        sheen: f32,
        phase_slide: f32,
        spatial_scale: f32,
    ) -> Result<(), String> {
        let ref_amt = refraction.clamp(0.0, 1.0);
        let sh = sheen.clamp(0.0, 1.0);
        if ref_amt <= 1e-4 && sh <= 1e-4 {
            return Ok(());
        }
        let pitch_px = (pitch.clamp(6.0, 64.0) * spatial_scale.max(0.05)).max(2.0);
        let (sin_a, cos_a) = angle.to_radians().sin_cos();
        self.dispatch_optics_scuff(
            OpticsScuffUniform {
                width: self.width,
                height: self.height,
                op: 0,
                mode,
                seed: 0,
                step_px: 1,
                _p0: 0,
                _p1: 0,
                f0: pitch_px,
                f1: ref_amt,
                f2: sh,
                f3: sin_a,
                f4: cos_a,
                f5: phase_slide,
                f6: 0.0,
                f7: 0.0,
                f8: 0.0,
                f9: 0.0,
                f10: 0.0,
                f11: 0.0,
            },
            "lenticular",
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn run_diffraction(
        &mut self,
        mode: u32,
        pitch: f32,
        intensity: f32,
        angle: f32,
        anim_phase: f32,
        spatial_scale: f32,
    ) -> Result<(), String> {
        let inten = intensity.clamp(0.0, 1.0);
        if inten <= 1e-4 {
            return Ok(());
        }
        let s = spatial_scale.max(0.05);
        let rad = angle.to_radians();
        let (sin_a, cos_a) = rad.sin_cos();
        let step_px = (2.0 * s).round().max(1.0) as u32;
        self.dispatch_optics_scuff(
            OpticsScuffUniform {
                width: self.width,
                height: self.height,
                op: 1,
                mode,
                seed: 0,
                step_px,
                _p0: 0,
                _p1: 0,
                f0: pitch.clamp(0.3, 3.0),
                f1: inten,
                f2: anim_phase,
                f3: sin_a,
                f4: cos_a,
                f5: rad,
                f6: 1.0 / s,
                f7: 0.0,
                f8: 0.0,
                f9: 0.0,
                f10: 0.0,
                f11: 0.0,
            },
            "diffraction",
        )
    }

    pub fn run_calcite_split(
        &mut self,
        separation: f32,
        angle: f32,
        balance: f32,
        dispersion: f32,
        spatial_scale: f32,
    ) -> Result<(), String> {
        let sep = separation.clamp(0.0, 48.0) * spatial_scale.max(0.05);
        let disp = dispersion.clamp(0.0, 1.0);
        if sep <= 1e-3 && disp <= 1e-4 {
            return Ok(());
        }
        let rad = angle.to_radians();
        let (sin_a, cos_a) = rad.sin_cos();
        let wx = cos_a * sep;
        let wy = sin_a * sep;
        let disp_x = cos_a * sep * 0.14 * disp - sin_a * sep * 0.05 * disp;
        let disp_y = sin_a * sep * 0.14 * disp + cos_a * sep * 0.05 * disp;
        self.dispatch_optics_scuff(
            OpticsScuffUniform {
                width: self.width,
                height: self.height,
                op: 2,
                mode: 0,
                seed: 0,
                step_px: 1,
                _p0: 0,
                _p1: 0,
                f0: wx,
                f1: wy,
                f2: disp_x,
                f3: disp_y,
                f4: balance.clamp(0.0, 1.0),
                f5: disp,
                f6: sin_a,
                f7: cos_a,
                f8: 0.0,
                f9: 0.0,
                f10: 0.0,
                f11: 0.0,
            },
            "calcite_split",
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn run_scuff_scratches(
        &mut self,
        density: f32,
        depth: f32,
        angle: f32,
        curvature: f32,
        burr_sheen: f32,
        seed: u32,
    ) -> Result<(), String> {
        let dens = density.clamp(0.0, 1.0);
        let dep = depth.clamp(0.0, 1.0);
        let sheen = burr_sheen.clamp(0.0, 1.0);
        if dens <= 1e-4 || (dep <= 1e-4 && sheen <= 1e-4) {
            return Ok(());
        }
        let (sin_base, cos_base) = angle.to_radians().sin_cos();
        self.dispatch_optics_scuff(
            OpticsScuffUniform {
                width: self.width,
                height: self.height,
                op: 3,
                mode: 0,
                seed,
                step_px: 1,
                _p0: 0,
                _p1: 0,
                f0: dens,
                f1: dep,
                f2: sheen,
                f3: curvature.clamp(0.0, 1.0),
                f4: sin_base,
                f5: cos_base,
                f6: 36.0 + 48.0 * dens,
                f7: 0.0,
                f8: 0.0,
                f9: 0.0,
                f10: 0.0,
                f11: 0.0,
            },
            "scuff_scratches",
        )
    }

    pub fn run_print_wear(&mut self, u: PrintWearUniform) -> Result<(), String> {
        if u.amt <= 1e-4 {
            return Ok(());
        }
        let pipe = self.get_or_create_pipeline_with_helpers(
            "print_wear",
            PRINT_WEAR_WGSL,
            "main",
        )?;
        let ubuf = self
            .ctx
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("print_wear"),
                contents: bytemuck::bytes_of(&u),
                usage: wgpu::BufferUsages::UNIFORM,
            });
        self.dispatch_1to1(&pipe, &ubuf, "print_wear");
        Ok(())
    }
}
