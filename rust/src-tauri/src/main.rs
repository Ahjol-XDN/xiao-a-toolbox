//! 小A万能转换工具箱 RS — Tauri 2 入口
//!
//! 前端（web/）通过 shim 调用本进程的 Tauri 命令，
//! 命令命名与 electron 版 IPC 一一对应。

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod engines;
mod ffmpeg;
mod models;
mod pdf;
mod store;

use commands::*;
use ffmpeg::RunningProcesses;

fn panic_log(info: &std::panic::PanicHookInfo) {
    use std::io::Write;
    let path = std::env::temp_dir().join("xiaoa-panic.log");
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(f, "{:?}", info);
    }
}

fn main() {
    // 把 panic 写入日志，避免 release 下无声退出难以排查
    std::panic::set_hook(Box::new(panic_log));

    // 诊断模式：--engine-check 打印引擎解析结果后退出（CI / 排障用）
    if std::env::args().any(|a| a == "--engine-check") {
        let status = engines::status();
        println!("{}", serde_json::to_string_pretty(&status).unwrap_or_default());
        println!("ffmpeg: {}", engines::resolve().ffmpeg.display());
        println!("pandoc: {}", engines::resolve().pandoc.display());
        return;
    }

    // 无头转换自检：--selftest <input> <output>
    // 走与 UI 命令完全相同的参数构建 + 进程运行路径，用于排障 / CI。
    if std::env::args().any(|a| a == "--selftest") {
        let argv: Vec<String> = std::env::args().collect();
        let pos = argv.iter().position(|a| a == "--selftest").unwrap();
        let input = match argv.get(pos + 1) {
            Some(v) => v.clone(),
            None => {
                println!("usage: --selftest <input> <output>");
                return;
            }
        };
        let output = argv
            .get(pos + 2)
            .cloned()
            .unwrap_or_else(|| format!("{}.out.mkv", input));

        println!("input:  {}", input);
        println!("output: {}", output);
        if !std::path::Path::new(&input).exists() {
            println!("SELFTEST FAILED: input not found");
            return;
        }
        let running = RunningProcesses::new();
        let args = ffmpeg::build_video_args(&input, &output, None);
        println!("args:   {:?}", args);
        let rt = match tokio::runtime::Runtime::new() {
            Ok(rt) => rt,
            Err(e) => {
                println!("SELFTEST FAILED: runtime {}", e);
                return;
            }
        };
        let res = rt.block_on(ffmpeg::run_ffmpeg(None, &args, &running, "selftest"));
        match res {
            Ok(()) => {
                let size = std::fs::metadata(&output).map(|m| m.len()).unwrap_or(0);
                if size > 0 {
                    println!("SELFTEST PASSED: {} bytes", size);
                } else {
                    println!("SELFTEST FAILED: output empty");
                }
            }
            Err(e) => println!("SELFTEST FAILED: {}", e),
        }
        return;
    }

    let run_result = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .manage(std::sync::Arc::new(RunningProcesses::new()))
        .invoke_handler(tauri::generate_handler![
            // 对话框
            dialog_open_file,
            dialog_open_directory,
            dialog_save_file,
            // 配置 / 历史 / 通知 / 引擎状态
            config_get,
            config_set,
            history_get,
            history_add,
            history_clear,
            app_notify,
            app_get_engines,
            // ffprobe
            ffprobe_get_info,
            // 音视频
            ffmpeg_convert_video,
            ffmpeg_convert_audio,
            ffmpeg_convert_video_to_gif,
            ffmpeg_extract_audio,
            ffmpeg_extract_frame,
            ffmpeg_compress_video,
            ffmpeg_trim_video,
            ffmpeg_trim_audio,
            ffmpeg_audio_merge,
            ffmpeg_convert_image,
            // 文档
            pandoc_convert_document,
            // PDF
            pdf_merge,
            pdf_split,
            // 批量 / 取消
            batch_convert,
            convert_cancel,
        ])
        .run(tauri::generate_context!());

    if let Err(e) = run_result {
        use std::io::Write;
        let path = std::env::temp_dir().join("xiaoa-panic.log");
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
            let _ = writeln!(f, "tauri run error: {}", e);
        }
    }
}
