//! Engine resolution: mirrors electron/engines.ts behavior.
//!
//! Lookup order:
//!   1. Bundled engines next to the executable (Tauri resource dir / portable layout)
//!   2. resources/engines relative to src-tauri (dev mode)
//!   3. ffmpeg / pandoc on PATH

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::OnceLock;

use crate::models::EngineStatus;

pub struct EnginePaths {
    pub ffmpeg: PathBuf,
    pub ffprobe: PathBuf,
    pub pandoc: PathBuf,
}

static ENGINES: OnceLock<EnginePaths> = OnceLock::new();

/// Find the engine root directory (must contain ffmpeg/bin/ and/or pandoc/)
fn find_engine_root() -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = vec![];

    // 1. Dev mode: resources/engines relative to src-tauri (cargo run cwd)
    candidates.push(PathBuf::from("resources/engines"));
    if let Ok(manifest) = std::env::current_dir() {
        candidates.push(manifest.join("resources/engines"));
    }

    // 2. Release mode: next to the executable (Tauri resource dir / portable layout)
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            candidates.push(parent.join("resources").join("engines"));
            candidates.push(parent.join("engines"));
        }
    }

    candidates.into_iter().find(|c| c.is_dir())
}

/// Resolve all engine paths; missing engines fall back to PATH names
pub fn resolve() -> &'static EnginePaths {
    ENGINES.get_or_init(|| {
        let root = find_engine_root();

        let (ffmpeg, ffprobe) = match root.as_ref() {
            Some(root) => {
                let ff = root.join("ffmpeg").join("bin").join("ffmpeg.exe");
                let fp = root.join("ffmpeg").join("bin").join("ffprobe.exe");
                if ff.exists() && fp.exists() {
                    (ff, fp)
                } else {
                    (PathBuf::from("ffmpeg"), PathBuf::from("ffprobe"))
                }
            }
            None => (PathBuf::from("ffmpeg"), PathBuf::from("ffprobe")),
        };

        let pandoc = match root.as_ref() {
            Some(root) => {
                let p = root.join("pandoc").join("pandoc.exe");
                if p.exists() {
                    p
                } else {
                    PathBuf::from("pandoc")
                }
            }
            None => PathBuf::from("pandoc"),
        };

        EnginePaths {
            ffmpeg,
            ffprobe,
            pandoc,
        }
    })
}

/// Status query corresponding to electron detectEngines()
pub fn status() -> EngineStatus {
    let paths = resolve();
    let bundled = find_engine_root().is_some();

    let ffmpeg_ok = if bundled {
        paths.ffmpeg.exists()
    } else {
        crate::ffmpeg::probe_available(&paths.ffmpeg)
    };
    let pandoc_ok = if bundled {
        paths.pandoc.exists()
    } else {
        crate::ffmpeg::probe_available(&paths.pandoc)
    };

    let mut map = HashMap::new();
    map.insert("ffmpeg".into(), paths.ffmpeg.to_string_lossy().into_owned());
    map.insert(
        "ffprobe".into(),
        paths.ffprobe.to_string_lossy().into_owned(),
    );
    map.insert("pandoc".into(), paths.pandoc.to_string_lossy().into_owned());

    EngineStatus {
        ffmpeg: ffmpeg_ok,
        pandoc: pandoc_ok,
        libreoffice: false, // matches electron version: LibreOffice must be placed manually
        paths: map,
    }
}

/// Friendly pre-flight check with a Chinese error message
pub fn ensure_engines() -> Result<(), String> {
    let paths = resolve();
    if !paths.ffmpeg.exists() {
        return Err(format!(
            "FFmpeg not found (expected: {}). Put ffmpeg.exe into engines/ffmpeg/bin/, or install it on PATH.",
            paths.ffmpeg.display()
        ));
    }
    Ok(())
}

/// GPU hardware encoder detection (cached once per process)
struct HwEncoders {
    h264: Option<&'static str>,
    hevc: Option<&'static str>,
}

static HW_CACHE: OnceLock<HwEncoders> = OnceLock::new();

fn probe_encoder(exe: &std::path::Path, enc: &str) -> bool {
    let mut cmd = std::process::Command::new(exe);
    cmd.args([
        "-hide_banner",
        "-f",
        "lavfi",
        "-i",
        "color=black:s=64x64:d=0.1",
        "-c:v",
        enc,
        "-f",
        "null",
        "-",
    ]);
    cmd.stdout(std::process::Stdio::null());
    cmd.stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    cmd.status().map(|s| s.success()).unwrap_or(false)
}

/// Returns an available hardware encoder for the codec ("h264" / "hevc")
pub fn hardware_encoder(codec: &str) -> Option<&'static str> {
    let cache = HW_CACHE.get_or_init(|| {
        let exe = &resolve().ffmpeg;
        let mut h264 = None;
        let mut hevc = None;
        for cand in ["h264_nvenc", "h264_qsv", "h264_amf"] {
            if probe_encoder(exe, cand) {
                h264 = Some(cand);
                break;
            }
        }
        for cand in ["hevc_nvenc", "hevc_qsv", "hevc_amf"] {
            if probe_encoder(exe, cand) {
                hevc = Some(cand);
                break;
            }
        }
        HwEncoders { h264, hevc }
    });
    match codec {
        "hevc" | "libx265" => cache.hevc,
        _ => cache.h264,
    }
}

/// Diagnostic helper (used by tests)
pub fn engine_root() -> Option<PathBuf> {
    find_engine_root()
}
