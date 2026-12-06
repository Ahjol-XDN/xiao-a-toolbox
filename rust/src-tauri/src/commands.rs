//! Tauri 命令层：与前端 shim 的调用契约一一对应。
//!
//! 命名规则：Rust 函数 snake_case ↔ 前端 invoke 的命令名（shim 已做映射）。

use serde::Deserialize;
use serde_json::Value;
use tauri::{AppHandle, State};
use tauri_plugin_dialog::DialogExt;

use crate::engines;
use crate::ffmpeg::{self, RunningProcesses};
use crate::models::{ConvertOptions, EngineStatus, Params, ProgressInfo};
use crate::pdf;
use crate::store;

// ── 对话框（tauri-plugin-dialog）─────────────────────────

#[tauri::command]
pub async fn dialog_open_file(
    app: AppHandle,
    filters: Option<Vec<FileFilter>>,
) -> Result<Vec<String>, String> {
    let mut builder = app.dialog().file();
    if let Some(filters) = filters {
        for f in filters {
            let exts: Vec<&str> = f.extensions.iter().map(|s| s.as_str()).collect();
            builder = builder.add_filter(f.name.as_str(), &exts);
        }
    }
    match builder.blocking_pick_files() {
        Some(paths) => Ok(paths
            .iter()
            .filter_map(|p| p.as_path().map(|x| x.display().to_string()))
            .collect()),
        None => Ok(vec![]),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileFilter {
    name: String,
    extensions: Vec<String>,
}

#[tauri::command]
pub async fn dialog_open_directory(app: AppHandle) -> Result<Option<String>, String> {
    match app.dialog().file().blocking_pick_folder() {
        Some(p) => Ok(p.as_path().map(|x| x.display().to_string())),
        None => Ok(None),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveOptions {
    filters: Option<Vec<FileFilter>>,
    default_path: Option<String>,
}

#[tauri::command]
pub async fn dialog_save_file(
    app: AppHandle,
    options: Option<SaveOptions>,
) -> Result<Option<String>, String> {
    let mut builder = app.dialog().file();
    if let Some(opts) = options {
        if let Some(default) = opts.default_path {
            builder = builder.set_file_name(default.as_str());
        }
        for f in opts.filters.unwrap_or_default() {
            let exts: Vec<&str> = f.extensions.iter().map(|s| s.as_str()).collect();
            builder = builder.add_filter(f.name.as_str(), &exts);
        }
    }
    match builder.blocking_save_file() {
        Some(p) => Ok(p.as_path().map(|x| x.display().to_string())),
        None => Ok(None),
    }
}

// ── 配置 / 历史 / 通知 ───────────────────────────────────

#[tauri::command]
pub async fn config_get(key: Option<String>) -> Result<Value, String> {
    store::config_get(key)
}

#[tauri::command]
pub async fn config_set(key: String, value: Value) -> Result<Value, String> {
    store::config_set(key, value)
}

#[tauri::command]
pub async fn history_get() -> Result<Vec<Value>, String> {
    store::history_get()
}

#[tauri::command]
pub async fn history_add(entry: Value) -> Result<Vec<Value>, String> {
    store::history_add(entry)
}

#[tauri::command]
pub async fn history_clear() -> Result<Vec<Value>, String> {
    store::history_clear()
}

#[tauri::command]
pub async fn app_notify(app: AppHandle, title: String, body: String) -> Result<(), String> {
    use tauri_plugin_notification::NotificationExt;
    app.notification()
        .builder()
        .title(title)
        .body(body)
        .show()
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub async fn app_get_engines() -> Result<EngineStatus, String> {
    Ok(engines::status())
}

// ── ffprobe ──────────────────────────────────────────────

#[tauri::command]
pub async fn ffprobe_get_info(path: String) -> Result<Value, String> {
    ffmpeg::run_ffprobe(&path)
}

// ── 音视频转换 ───────────────────────────────────────────

async fn run_conversion(
    app: &AppHandle,
    opts: &ConvertOptions,
    running: &RunningProcesses,
    build: impl FnOnce(&str, &str, Option<&Params>) -> Vec<String>,
) -> Result<String, String> {
    // 输出目录兜底（与 electron 版一致：源文件同目录）
    let output = opts.output_path.clone();
    ffmpeg::ensure_output_writable(&output)?;

    let args = build(&opts.input_path, &output, opts.params.as_ref());
    let label = format!("{}.{}", file_stem(&opts.input_path), opts.format);
    ffmpeg::run_ffmpeg(Some(app), &args, running, &label).await?;
    Ok(output)
}

#[tauri::command]
pub async fn ffmpeg_convert_video(
    app: AppHandle,
    opts: ConvertOptions,
    running: State<'_, std::sync::Arc<RunningProcesses>>,
) -> Result<String, String> {
    run_conversion(&app, &opts, &running, ffmpeg::build_video_args).await
}

#[tauri::command]
pub async fn ffmpeg_convert_audio(
    app: AppHandle,
    opts: ConvertOptions,
    running: State<'_, std::sync::Arc<RunningProcesses>>,
) -> Result<String, String> {
    run_conversion(&app, &opts, &running, ffmpeg::build_audio_args).await
}

#[tauri::command]
pub async fn ffmpeg_convert_video_to_gif(
    app: AppHandle,
    opts: ConvertOptions,
    running: State<'_, std::sync::Arc<RunningProcesses>>,
) -> Result<String, String> {
    let output = opts.output_path.clone();
    ffmpeg::ensure_output_writable(&output)?;
    let fps = opts
        .params
        .as_ref()
        .and_then(|p| p.get_num("fps"))
        .unwrap_or(10.0);
    let resolution = opts
        .params
        .as_ref()
        .and_then(|p| str_param(p, "resolution"))
        .unwrap_or_else(|| "480:-1".into());
    let args = ffmpeg::build_gif_args(&opts.input_path, &output, fps, &resolution);
    let label = format!("{} → GIF", file_stem(&opts.input_path));
    ffmpeg::run_ffmpeg(Some(&app), &args, &running, &label).await?;
    Ok(output)
}

#[tauri::command]
pub async fn ffmpeg_extract_audio(
    app: AppHandle,
    opts: ConvertOptions,
    running: State<'_, std::sync::Arc<RunningProcesses>>,
) -> Result<String, String> {
    run_conversion(&app, &opts, &running, ffmpeg::build_extract_audio_args).await
}

#[tauri::command]
pub async fn ffmpeg_extract_frame(
    app: AppHandle,
    opts: ConvertOptions,
    running: State<'_, std::sync::Arc<RunningProcesses>>,
) -> Result<String, String> {
    let output = opts.output_path.clone();
    ffmpeg::ensure_output_writable(&output)?;
    let time_val = opts
        .params
        .as_ref()
        .and_then(|p| ffmpeg::time_string(p, "time"))
        .or_else(|| opts.params.as_ref().and_then(|p| ffmpeg::time_string(p, "start")));
    let resolution = opts
        .params
        .as_ref()
        .and_then(|p| str_param(p, "resolution"));
    let args = ffmpeg::build_extract_frame_args(
        &opts.input_path,
        &output,
        time_val.as_deref(),
        resolution.as_deref(),
    );
    let label = format!("{} → 截图", file_stem(&opts.input_path));
    ffmpeg::run_ffmpeg(Some(&app), &args, &running, &label).await?;
    Ok(output)
}

#[tauri::command]
pub async fn ffmpeg_compress_video(
    app: AppHandle,
    opts: ConvertOptions,
    running: State<'_, std::sync::Arc<RunningProcesses>>,
) -> Result<String, String> {
    run_conversion(&app, &opts, &running, ffmpeg::build_compress_args).await
}

#[tauri::command]
pub async fn ffmpeg_trim_video(
    app: AppHandle,
    opts: ConvertOptions,
    running: State<'_, std::sync::Arc<RunningProcesses>>,
) -> Result<String, String> {
    let output = opts.output_path.clone();
    ffmpeg::ensure_output_writable(&output)?;
    let start = opts.params.as_ref().and_then(|p| ffmpeg::time_string(p, "start"));
    let end = opts.params.as_ref().and_then(|p| ffmpeg::time_string(p, "end"));
    let args = ffmpeg::build_trim_video_args(
        &opts.input_path,
        &output,
        start.as_deref(),
        end.as_deref(),
    );
    let label = format!("{} → 裁剪", file_stem(&opts.input_path));
    ffmpeg::run_ffmpeg(Some(&app), &args, &running, &label).await?;
    Ok(output)
}

#[tauri::command]
pub async fn ffmpeg_trim_audio(
    app: AppHandle,
    opts: ConvertOptions,
    running: State<'_, std::sync::Arc<RunningProcesses>>,
) -> Result<String, String> {
    let output = opts.output_path.clone();
    ffmpeg::ensure_output_writable(&output)?;
    let start = opts.params.as_ref().and_then(|p| ffmpeg::time_string(p, "start"));
    let end = opts.params.as_ref().and_then(|p| ffmpeg::time_string(p, "end"));
    let args = ffmpeg::build_trim_audio_args(
        &opts.input_path,
        &output,
        start.as_deref(),
        end.as_deref(),
    );
    let label = format!("{} → 裁剪", file_stem(&opts.input_path));
    ffmpeg::run_ffmpeg(Some(&app), &args, &running, &label).await?;
    Ok(output)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioMergeOptions {
    input_paths: Vec<String>,
    output_path: String,
    #[allow(dead_code)]
    format: String,
    params: Option<Params>,
}

#[tauri::command]
pub async fn ffmpeg_audio_merge(
    app: AppHandle,
    opts: AudioMergeOptions,
    running: State<'_, std::sync::Arc<RunningProcesses>>,
) -> Result<String, String> {
    ffmpeg::ensure_output_writable(&opts.output_path)?;

    // concat demuxer 列表文件（与 electron 版一致：正斜杠路径）
    let list_content: String = opts
        .input_paths
        .iter()
        .map(|p| format!("file '{}'", p.replace('\\', "/")))
        .collect::<Vec<_>>()
        .join("\n");
    let tmp_dir = std::env::temp_dir();
    let list_path = tmp_dir.join(format!("ffmpeg-concat-{}.txt", now_millis()));
    tokio::fs::write(&list_path, list_content)
        .await
        .map_err(|e| format!("写入临时列表失败：{}", e))?;

    let args = vec![
        "-y".into(),
        "-f".into(),
        "concat".into(),
        "-safe".into(),
        "0".into(),
        "-i".into(),
        list_path.to_string_lossy().into_owned(),
        "-c".into(),
        "copy".into(),
        opts.output_path.clone(),
    ];
    let label = format!(
        "合并 {} 个音频 → {}",
        opts.input_paths.len(),
        file_stem(&opts.output_path)
    );
    let result = ffmpeg::run_ffmpeg(Some(&app), &args, &running, &label).await;
    let _ = tokio::fs::remove_file(&list_path).await;
    result?;
    Ok(opts.output_path)
}

#[tauri::command]
pub async fn ffmpeg_convert_image(
    app: AppHandle,
    opts: ConvertOptions,
    running: State<'_, std::sync::Arc<RunningProcesses>>,
) -> Result<String, String> {
    run_conversion(&app, &opts, &running, ffmpeg::build_image_args).await
}

// ── 文档转换（pandoc）────────────────────────────────────

#[tauri::command]
pub async fn pandoc_convert_document(
    _app: AppHandle,
    opts: ConvertOptions,
) -> Result<String, String> {
    let output = opts.output_path.clone();
    ffmpeg::ensure_output_writable(&output)?;

    let pandoc = engines::resolve().pandoc.clone();
    let mut args: Vec<String> = vec![
        opts.input_path.clone(),
        "-o".into(),
        output.clone(),
        "--standalone".into(),
    ];
    if opts.params.as_ref().and_then(|p| p.toc).unwrap_or(false) {
        args.push("--toc".into());
    }

    let mut pandoc_cmd = tokio::process::Command::new(&pandoc);
    pandoc_cmd.args(&args);
    #[cfg(windows)]
    pandoc_cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    let out = pandoc_cmd
        .output()
        .await
        .map_err(|e| format!("启动 Pandoc 失败（{}）：{}", pandoc.display(), e))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    Ok(output)
}

// ── PDF ──────────────────────────────────────────────────

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PdfMergeOptions {
    input_paths: Vec<String>,
    output_path: String,
}

#[tauri::command]
pub async fn pdf_merge(opts: PdfMergeOptions) -> Result<String, String> {
    ffmpeg::ensure_output_writable(&opts.output_path)?;
    pdf::merge(&opts.input_paths, &opts.output_path)?;
    Ok(opts.output_path.clone())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SplitRange {
    start: u32,
    end: u32,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PdfSplitOptions {
    input_path: String,
    output_dir: String,
    ranges: Vec<SplitRange>,
}

#[tauri::command]
pub async fn pdf_split(opts: PdfSplitOptions) -> Result<Vec<String>, String> {
    let ranges: Vec<(u32, u32)> = opts.ranges.iter().map(|r| (r.start, r.end)).collect();
    pdf::split(&opts.input_path, &opts.output_dir, &ranges)
}

// ── 批量转换（并发信号量，与 electron 串行版相比的优化点）────

#[tauri::command]
pub async fn batch_convert(
    app: AppHandle,
    tasks: Vec<ConvertOptions>,
    running: State<'_, std::sync::Arc<RunningProcesses>>,
) -> Result<Vec<String>, String> {
    let semaphore = std::sync::Arc::new(tokio::sync::Semaphore::new(2));

    let mut handles = Vec::new();
    for (_i, task) in tasks.into_iter().enumerate() {
        let app = app.clone();
        let sem = semaphore.clone();
        let running = running.inner().clone();
        handles.push(tokio::spawn(async move {
            let _permit = sem.acquire_owned().await;
            run_conversion(&app, &task, &running, ffmpeg::build_video_args).await
        }));
    }

    let mut results = Vec::new();
    for h in handles {
        match h.await {
            Ok(Ok(out)) => results.push(out),
            _ => results.push("FAILED: conversion error".to_string()),
        }
    }
    Ok(results)
}

#[tauri::command]
pub async fn convert_cancel(running: State<'_, std::sync::Arc<RunningProcesses>>) -> Result<(), String> {
    running.cancel_all().await;
    Ok(())
}

// ── 辅助 ─────────────────────────────────────────────────

fn file_stem(path: &str) -> String {
    std::path::Path::new(path)
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "file".into())
}

fn str_param(p: &Params, key: &str) -> Option<String> {
    match key {
        "resolution" => p
            .resolution
            .as_ref()
            .and_then(|v| v.as_str().map(|s| s.to_string())),
        _ => None,
    }
}

fn now_millis() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// 预留：批量进度事件（当前 ProgressInfo.raw 已含任务标签）
#[allow(dead_code)]
fn _unused(_: ProgressInfo) {}
