//! 引擎解析：复刻 electron/engines.ts 的行为。
//!
//! 查找顺序：
//!   1. 开发模式：相对 src-tauri 的 resources/engines
//!   2. 发布模式：可执行文件旁的 engines（Tauri resource 目录）
//!   3. PATH 中的 ffmpeg / pandoc

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use crate::models::EngineStatus;

pub struct EnginePaths {
    pub ffmpeg: PathBuf,
    pub ffprobe: PathBuf,
    pub pandoc: PathBuf,
}

static ENGINES: OnceLock<EnginePaths> = OnceLock::new();

/// 查找引擎根目录（同时包含 ffmpeg 与 pandoc 的优先）
fn find_engine_root() -> Option<PathBuf> {
    let candidates: Vec<PathBuf> = {
        let mut v = vec![];
        // 1. 开发模式（cargo run 的 cwd 是 src-tauri）
        v.push(PathBuf::from("resources/engines"));
        // 2. 发布模式：exe 旁的 engines（Tauri 把 resources 平铺到 resource_dir）
        if let Ok(exe) = std::env::current_exe() {
            if let Some(parent) = exe.parent() {
                v.push(parent.join("resources").join("engines"));
                v.push(parent.join("engines"));
            }
        }
        // 3. 可执行文件所在目录本身（便携版布局）
        if let Ok(exe) = std::env::current_exe() {
            if let Some(parent) = exe.parent() {
                v.push(parent.join("engines"));
            }
        }
        v
    };

    for c in candidates {
        if c.is_dir() {
            return Some(c);
        }
        // 开发模式下 src-tauri 的相对路径 cwd 可能不同，尝试从 manifest 目录解析
        if let Ok(manifest) = std::env::current_dir() {
            let alt = manifest.join(&c);
            if alt.is_dir() {
                return Some(alt);
            }
        }
    }
    None
}

/// 解析全部引擎路径；未找到的引擎回退到 PATH 名称（ffmpeg / pandoc）
pub fn resolve() -> &'static EnginePaths {
    ENGINES.get_or_init(|| {
        let root = find_engine_root();

        let (ffmpeg, ffprobe, from_bundled) = match root.as_ref() {
            Some(root) => {
                let ff = root.join("ffmpeg").join("bin").join("ffmpeg.exe");
                let fp = root.join("ffmpeg").join("bin").join("ffprobe.exe");
                if ff.exists() && fp.exists() {
                    (ff, fp, true)
                } else {
                    (PathBuf::from("ffmpeg"), PathBuf::from("ffprobe"), false)
                }
            }
            None => (PathBuf::from("ffmpeg"), PathBuf::from("ffprobe"), false),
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

        // pandoc 可能单独存在（root 为 None 时）
        let _ = from_bundled;

        EnginePaths {
            ffmpeg,
            ffprobe,
            pandoc,
        }
    })
}

/// 与 electron detectEngines() 对应的状态查询
pub fn status() -> EngineStatus {
    let paths = resolve();
    let bundled = find_engine_root().is_some();

    // PATH 兜底可用性检测：尝试 --version（仅在非 bundled 时确认）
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
    map.insert("ffprobe".into(), paths.ffprobe.to_string_lossy().into_owned());
    map.insert("pandoc".into(), paths.pandoc.to_string_lossy().into_owned());

    EngineStatus {
        ffmpeg: ffmpeg_ok,
        pandoc: pandoc_ok,
        libreoffice: false, // 与 electron 版一致：LibreOffice 需手动放置
        paths: map,
    }
}

/// 供测试/诊断使用
pub fn engine_root() -> Option<PathBuf> {
    find_engine_root()
}

/// 校验路径是否存在（供命令层做友好报错）
pub fn ensure_engines() -> Result<(), String> {
    let paths = resolve();
    if !paths.ffmpeg.exists() {
        return Err(format!(
            "未找到 FFmpeg（期望路径 {}）。请将 ffmpeg.exe 放入 engines/ffmpeg/bin/，或安装到 PATH。",
            paths.ffmpeg.display()
        ));
    }
    Ok(())
}

#[allow(dead_code)]
pub fn _ensure_path(p: &Path) -> bool {
    p.exists()
}
