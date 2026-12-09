use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HwEncodeMode {
    #[default]
    Auto,
    Off,
}

impl HwEncodeMode {
    pub fn parse_str(s: &str) -> Result<Self, String> {
        match s.trim().to_ascii_lowercase().as_str() {
            "auto" | "hw" | "on" | "true" => Ok(Self::Auto),
            "off" | "cpu" | "sw" | "software" | "false" => Ok(Self::Off),
            other => Err(format!(
                "Invalid --hw-encode '{other}' (expected 'auto' or 'off')"
            )),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum HwH264Encoder {
    Vaapi { device: PathBuf },
    Nvenc,
    VideoToolbox,
    SoftwareLibx264,
}

impl HwH264Encoder {
    pub fn codec_name(&self) -> &'static str {
        match self {
            Self::Vaapi { .. } => "h264_vaapi",
            Self::Nvenc => "h264_nvenc",
            Self::VideoToolbox => "h264_videotoolbox",
            Self::SoftwareLibx264 => "libx264",
        }
    }

    pub fn is_hardware(&self) -> bool {
        !matches!(self, Self::SoftwareLibx264)
    }

    pub fn display_label(&self) -> String {
        match self {
            Self::Vaapi { device } => format!("VA-API ({})", device.display()),
            Self::Nvenc => "NVIDIA NVENC".to_string(),
            Self::VideoToolbox => "Apple VideoToolbox".to_string(),
            Self::SoftwareLibx264 => "CPU libx264".to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HwVideoProbe {
    pub encoder: HwH264Encoder,
    pub codec: String,
    pub label: String,
    pub hardware_available: bool,
}

static HW_VIDEO_PROBE: OnceLock<HwVideoProbe> = OnceLock::new();

fn find_vaapi_render_nodes() -> Vec<PathBuf> {
    let mut nodes = Vec::new();
    let default = PathBuf::from("/dev/dri/renderD128");
    if default.exists() {
        nodes.push(default);
    }
    if let Ok(entries) = std::fs::read_dir("/dev/dri") {
        let mut extras: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.starts_with("renderD"))
                    && !nodes.contains(p)
            })
            .collect();
        extras.sort();
        nodes.extend(extras);
    }
    nodes
}

fn run_live_probe(args: &[&str]) -> bool {
    Command::new("ffmpeg")
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

fn probe_hw_h264_encoder_uncached() -> HwVideoProbe {
    #[cfg(target_os = "linux")]
    for node in find_vaapi_render_nodes() {
        let dev_str = node.to_string_lossy().into_owned();
        if run_live_probe(&[
            "-hide_banner",
            "-v",
            "error",
            "-vaapi_device",
            &dev_str,
            "-f",
            "lavfi",
            "-i",
            "color=c=black:s=128x128:d=0.04",
            "-vf",
            "format=nv12,hwupload",
            "-c:v",
            "h264_vaapi",
            "-frames:v",
            "1",
            "-f",
            "null",
            "-",
        ]) {
            let enc = HwH264Encoder::Vaapi { device: node };
            return HwVideoProbe {
                codec: enc.codec_name().to_string(),
                label: enc.display_label(),
                hardware_available: true,
                encoder: enc,
            };
        }
    }

    #[cfg(any(target_os = "linux", target_os = "windows"))]
    if run_live_probe(&[
        "-hide_banner",
        "-v",
        "error",
        "-f",
        "lavfi",
        "-i",
        "color=c=black:s=128x128:d=0.04",
        "-c:v",
        "h264_nvenc",
        "-frames:v",
        "1",
        "-f",
        "null",
        "-",
    ]) {
        let enc = HwH264Encoder::Nvenc;
        return HwVideoProbe {
            codec: enc.codec_name().to_string(),
            label: enc.display_label(),
            hardware_available: true,
            encoder: enc,
        };
    }

    #[cfg(target_os = "macos")]
    if run_live_probe(&[
        "-hide_banner",
        "-v",
        "error",
        "-f",
        "lavfi",
        "-i",
        "color=c=black:s=128x128:d=0.04",
        "-c:v",
        "h264_videotoolbox",
        "-frames:v",
        "1",
        "-f",
        "null",
        "-",
    ]) {
        let enc = HwH264Encoder::VideoToolbox;
        return HwVideoProbe {
            codec: enc.codec_name().to_string(),
            label: enc.display_label(),
            hardware_available: true,
            encoder: enc,
        };
    }

    let enc = HwH264Encoder::SoftwareLibx264;
    HwVideoProbe {
        codec: enc.codec_name().to_string(),
        label: enc.display_label(),
        hardware_available: false,
        encoder: enc,
    }
}

pub fn probe_hw_h264_encoder() -> &'static HwVideoProbe {
    HW_VIDEO_PROBE.get_or_init(probe_hw_h264_encoder_uncached)
}

pub fn resolve_h264_encoder(mode: HwEncodeMode) -> HwH264Encoder {
    match mode {
        HwEncodeMode::Off => HwH264Encoder::SoftwareLibx264,
        HwEncodeMode::Auto => probe_hw_h264_encoder().encoder.clone(),
    }
}

#[allow(clippy::too_many_arguments)]
pub fn build_rawvideo_mp4_ffmpeg_command(
    render_w: u32,
    render_h: u32,
    target_w: u32,
    target_h: u32,
    fps_str: &str,
    base_vf: &str,
    crf: u32,
    x264_preset: &str,
    x264_params: Option<&str>,
    mode: HwEncodeMode,
    output_path: &Path,
) -> (Command, HwH264Encoder) {
    let encoder = if target_w < 128 || target_h < 128 || target_w > 4096 || target_h > 4096 {
        HwH264Encoder::SoftwareLibx264
    } else {
        resolve_h264_encoder(mode)
    };
    let size_arg = format!("{render_w}x{render_h}");
    let mut cmd = Command::new("ffmpeg");
    cmd.args(["-y", "-v", "error"]);

    if let HwH264Encoder::Vaapi { ref device } = encoder {
        cmd.arg("-vaapi_device").arg(device);
    }

    cmd.args([
        "-f",
        "rawvideo",
        "-pix_fmt",
        "rgba",
        "-s",
        &size_arg,
        "-r",
        fps_str,
        "-i",
        "-",
        "-an",
    ]);

    match &encoder {
        HwH264Encoder::Vaapi { .. } => {
            let vf = if base_vf.is_empty() {
                "format=nv12,hwupload".to_string()
            } else {
                format!("{base_vf},format=nv12,hwupload")
            };
            let qp = crf.clamp(14, 34).to_string();
            cmd.args([
                "-vf",
                &vf,
                "-c:v",
                "h264_vaapi",
                "-qp",
                &qp,
                "-movflags",
                "+faststart",
            ]);
        }
        HwH264Encoder::Nvenc => {
            let cq = crf.clamp(14, 34).to_string();
            if !base_vf.is_empty() {
                cmd.args(["-vf", base_vf]);
            }
            cmd.args([
                "-c:v",
                "h264_nvenc",
                "-rc",
                "vbr",
                "-cq",
                &cq,
                "-b:v",
                "0",
                "-preset",
                "p5",
                "-pix_fmt",
                "yuv420p",
                "-movflags",
                "+faststart",
            ]);
        }
        HwH264Encoder::VideoToolbox => {
            let q = (100u32.saturating_sub(crf.clamp(10, 45) * 2)).clamp(35, 85).to_string();
            if !base_vf.is_empty() {
                cmd.args(["-vf", base_vf]);
            }
            cmd.args([
                "-c:v",
                "h264_videotoolbox",
                "-q:v",
                &q,
                "-pix_fmt",
                "yuv420p",
                "-movflags",
                "+faststart",
            ]);
        }
        HwH264Encoder::SoftwareLibx264 => {
            let crf_str = crf.to_string();
            if !base_vf.is_empty() {
                cmd.args(["-vf", base_vf]);
            }
            cmd.args([
                "-c:v",
                "libx264",
                "-crf",
                &crf_str,
                "-preset",
                x264_preset,
                "-pix_fmt",
                "yuv420p",
            ]);
            if let Some(params) = x264_params {
                cmd.args(["-x264-params", params]);
            }
            cmd.args(["-movflags", "+faststart"]);
        }
    }

    cmd.arg(output_path);
    (cmd, encoder)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hw_encode_mode_off_always_selects_libx264() {
        let enc = resolve_h264_encoder(HwEncodeMode::Off);
        assert_eq!(enc, HwH264Encoder::SoftwareLibx264);
        assert!(!enc.is_hardware());
        assert_eq!(enc.codec_name(), "libx264");
    }

    #[test]
    fn hw_encode_probe_returns_consistent_codec_and_command() {
        let probe = probe_hw_h264_encoder();
        assert_eq!(probe.codec, probe.encoder.codec_name());
        assert_eq!(probe.hardware_available, probe.encoder.is_hardware());

        let (cmd, enc) = build_rawvideo_mp4_ffmpeg_command(
            128,
            128,
            128,
            128,
            "24.000",
            "pad=128:128:0:0:black",
            18,
            "medium",
            None,
            HwEncodeMode::Auto,
            Path::new("/tmp/test_probe.mp4"),
        );
        assert_eq!(enc, probe.encoder);
        let args: Vec<String> = cmd
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert!(args.contains(&enc.codec_name().to_string()));
    }
}
