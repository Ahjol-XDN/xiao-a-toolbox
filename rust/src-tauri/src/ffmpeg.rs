//! FFmpeg / ffprobe 封装：进程运行、进度解析、参数构建。
//!
//! 行为与 electron/ipc/ffmpeg.ts + electron/utils.ts 严格对齐，
//! 并在此基础上增加：任务级取消句柄、批量并发支持。

use std::process::Stdio;

use serde_json::Value;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, BufReader};
use tokio::process::Command;
use tokio::sync::Mutex;

use crate::models::Params;

/// 运行中的进程 PID 集合（用于 convert:cancel）
#[derive(Default)]
pub struct RunningProcesses {
    pub pids: Mutex<Vec<u32>>,
}

impl RunningProcesses {
    pub fn new() -> Self {
        Self::default()
    }

    pub async fn register(&self, pid: u32) {
        self.pids.lock().await.push(pid);
    }

    pub async fn unregister(&self, pid: u32) {
        let mut g = self.pids.lock().await;
        if let Some(pos) = g.iter().position(|p| *p == pid) {
            g.remove(pos);
        }
    }

    /// 取消所有正在运行的进程（convert:cancel）
    pub async fn cancel_all(&self) {
        let pids: Vec<u32> = self.pids.lock().await.drain(..).collect();
        for pid in pids {
            kill_pid(pid).await;
        }
    }
}

/// Windows: taskkill /F /T /PID 强杀进程树
async fn kill_pid(pid: u32) {
    #[cfg(windows)]
    {
        let mut tk = Command::new("taskkill");
        tk.args([
            "/PID".to_string(),
            pid.to_string(),
            "/F".to_string(),
            "/T".to_string(),
        ]);
        #[cfg(windows)]
        tk.creation_flags(0x0800_0000);
        let _ = tk.output().await;
    }
    #[cfg(not(windows))]
    {
        let _ = pid;
    }
}

/// 解析 ffmpeg stderr 的进度行（复刻 parseFfmpegProgress）
pub fn parse_ffmpeg_progress(line: &str) -> Option<crate::models::ProgressInfo> {
    parse_progress_with_duration(line, extract_duration(line))
}

/// 进度解析核心：duration 可由调用方跨行持有（ffmpeg 的 Duration 只出现在文件头行）
pub fn parse_progress_with_duration(
    line: &str,
    duration: Option<f64>,
) -> Option<crate::models::ProgressInfo> {
    let time_idx = line.find("time=")?;
    let rest = &line[time_idx + 5..];
    let time_str = regex_like_time(rest)?;
    let time_seconds = parse_hhmmss(time_str)?;

    // 与 electron 版一致：Duration 缺失时 percent 为 0，但仍返回进度
    let percent = match duration {
        Some(d) if d > 0.0 => ((time_seconds / d) * 100.0).round() as u32,
        _ => 0,
    };
    let percent = percent.min(100);
    let speed = extract_speed(line);

    Some(crate::models::ProgressInfo {
        percent,
        time: format!("time={}", time_str),
        speed,
        raw: line.to_string(),
    })
}

/// 手写正则等价物：匹配 HH:MM:SS.cc（不引入 regex crate）
fn regex_like_time(s: &str) -> Option<&str> {
    let bytes = s.as_bytes();
    // HH:MM:SS.cc — 小数点在索引 8（秒是两位数）
    if bytes.len() < 11 || bytes[2] != b':' || bytes[5] != b':' || bytes[8] != b'.' {
        return None;
    }
    if !(bytes[0].is_ascii_digit()
        && bytes[1].is_ascii_digit()
        && bytes[3].is_ascii_digit()
        && bytes[4].is_ascii_digit()
        && bytes[6].is_ascii_digit()
        && bytes[7].is_ascii_digit())
    {
        return None;
    }
    // 截断到第一个非时间字符（空白、逗号等）
    let end = s
        .char_indices()
        .find(|(_, c)| !c.is_ascii_digit() && *c != ':' && *c != '.')
        .map(|(i, _)| i)
        .unwrap_or(s.len());
    Some(&s[..end])
}

/// 解析 "HH:MM:SS.cc" 为秒
pub fn parse_hhmmss(s: &str) -> Option<f64> {
    let parts: Vec<&str> = s.split(':').collect();
    if parts.len() != 3 {
        return None;
    }
    let h: f64 = parts[0].parse().ok()?;
    let m: f64 = parts[1].parse().ok()?;
    let sec: f64 = parts[2].parse().ok()?;
    Some(h * 3600.0 + m * 60.0 + sec)
}

/// 提取 "Duration: HH:MM:SS.cc" 中的时长（秒）
fn extract_duration(line: &str) -> Option<f64> {
    let idx = line.find("Duration:")?;
    let rest = line[idx + "Duration:".len()..].trim_start();
    parse_hhmmss(regex_like_time(rest)?)
}

/// 提取 "speed= 1.5x" 中的倍率
fn extract_speed(line: &str) -> String {
    if let Some(idx) = line.find("speed=") {
        let rest = line[idx + "speed=".len()..].trim_start();
        let end = rest
            .find(|c: char| !c.is_ascii_digit() && c != '.')
            .unwrap_or(rest.len());
        if end > 0 {
            return format!("{}x", &rest[..end]);
        }
    }
    String::new()
}

/// 探测 PATH 中的引擎是否可用（--version 快速验证）
pub fn probe_available(program: &std::path::Path) -> bool {
    let program = program.to_path_buf();
    std::thread::spawn(move || {
        let mut cmd = std::process::Command::new(&program);
        cmd.arg("--version");
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        cmd.output().is_ok()
    })
    .join()
    .unwrap_or(false)
}

/// 运行 ffmpeg，实时把进度事件发射到前端（复刻 runFfmpeg + sendProgress）
pub async fn run_ffmpeg(
    app: Option<&tauri::AppHandle>,
    args: &[String],
    running: &RunningProcesses,
    label: &str,
) -> Result<(), String> {
    crate::engines::ensure_engines()?;

    let exe = crate::engines::resolve().ffmpeg.clone();

    let mut cmd = Command::new(&exe);
    cmd.args(args)
        .stderr(Stdio::piped())
        .stdout(Stdio::null())
        .stdin(Stdio::null());
    // 关键：GUI 程序启动 console 子进程必须隐藏窗口，否则会弹出黑色控制台
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("启动 FFmpeg 失败（{}）：{}", exe.display(), e))?;

    let pid = child.id().unwrap_or(0);
    running.register(pid).await;

    let mut stderr = match child.stderr.take() {
        Some(s) => s,
        None => {
            running.unregister(pid).await;
            return Err("FFmpeg stderr 管道不可用".into());
        }
    };

    // ffmpeg 的进度行以 \r 结尾（同一行反复刷新），必须按块读取并同时按 \r/\n 切分，
    // 否则会一直缓冲到进程结束。Duration 只出现在文件头行，需要跨行记住。
    let mut duration: Option<f64> = None;
    let mut pending = String::new();
    let mut buf = [0u8; 8192];
    let debug = std::env::var("XIAOA_DEBUG")
        .ok()
        .map(|_| std::env::temp_dir().join("xiaoa-ffmpeg.log"));
    let parsed_count = std::cell::Cell::new(0usize);
    let emitted_count = std::cell::Cell::new(0usize);

    let emit_line = |line: &str,
                     duration: &mut Option<f64>,
                     parsed: &std::cell::Cell<usize>,
                     emitted: &std::cell::Cell<usize>| {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            return;
        }
        if let Some(d) = extract_duration(trimmed) {
            *duration = Some(d);
        }
        if let Some(mut info) = parse_progress_with_duration(trimmed, *duration) {
            parsed.set(parsed.get() + 1);
            info.raw = format!("[{}] {}", label, info.raw);
            if let Some(app) = app {
                use tauri::Emitter;
                if app.emit("progress", info).is_ok() {
                    emitted.set(emitted.get() + 1);
                }
            }
        }
    };

    loop {
        match stderr.read(&mut buf).await {
            Ok(0) => break,
            Ok(n) => {
                pending.push_str(&String::from_utf8_lossy(&buf[..n]));
                let mut start = 0usize;
                let mut cuts: Vec<usize> = Vec::new();
                for (i, ch) in pending.char_indices() {
                    if ch == '\r' || ch == '\n' {
                        cuts.push(i);
                    }
                }
                for i in cuts {
                    if i > start {
                        let line = pending[start..i].to_string();
                        emit_line(&line, &mut duration, &parsed_count, &emitted_count);
                    }
                    start = i + 1;
                }
                pending = pending[start..].to_string();
            }
            Err(e) => {
                running.unregister(pid).await;
                return Err(format!("读取 FFmpeg 输出失败：{}", e));
            }
        }
    }
    if !pending.is_empty() {
        let line = pending.clone();
        emit_line(&line, &mut duration, &parsed_count, &emitted_count);
    }
    if let Some(path) = debug {
        use std::io::Write;
        if let Ok(mut lf) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
            let _ = writeln!(
                lf,
                "label={} parsed={} emitted={}",
                label,
                parsed_count.get(),
                emitted_count.get()
            );
        }
    }

    match child.wait().await {
        Ok(status) => {
            running.unregister(pid).await;
            if status.success() {
                Ok(())
            } else {
                Err(format!("FFmpeg 退出码 {:?}", status.code()))
            }
        }
        Err(e) => {
            running.unregister(pid).await;
            Err(format!("等待 FFmpeg 失败：{}", e))
        }
    }
}

// ── 参数构建（复刻 buildVideoArgs 等）──────────────────────

/// 视频转换：codec / bitrate / resolution / crf / fps
pub fn build_video_args(input: &str, output: &str, params: Option<&Params>) -> Vec<String> {
    let mut args: Vec<String> = vec!["-y".into(), "-i".into(), input.into()];
    if let Some(p) = params {
        let codec = str_value(p, "codec");
        let is_copy = codec.as_deref() == Some("copy");
        let wants_hw = p.hwaccel.unwrap_or(false);
        // 选择编码器：copy 优先，其次 GPU 硬件编码，最后指定/默认软件编码
        let hw = if wants_hw && !is_copy && codec.as_deref().map_or(true, |c| c == "libx264" || c == "libx265") {
            crate::engines::hardware_encoder(match codec.as_deref() {
                Some("libx265") => "hevc",
                _ => "h264",
            })
        } else {
            None
        };
        let mut software = false;
        match (is_copy, hw, codec.clone()) {
            (true, _, _) => {
                args.push("-c:v".into());
                args.push("copy".into());
            }
            (false, Some(hw), _) => {
                args.push("-c:v".into());
                args.push(hw.to_string());
            }
            (false, None, Some(c)) => {
                args.push("-c:v".into());
                args.push(c);
                software = true;
            }
            (false, None, None) => {
                software = true;
            }
        }
        // 软件编码：默认用 veryfast 预设，明显更快
        if software {
            args.push("-preset".into());
            args.push("veryfast".into());
        }
        if let Some(b) = value_string(p, "bitrate") {
            args.push("-b:v".into());
            args.push(b);
        }
        if let Some(r) = str_value(p, "resolution") {
            args.push("-vf".into());
            args.push(format!("scale={}", r));
        }
        if let Some(crf) = num_value(p, "crf") {
            args.push("-crf".into());
            args.push(crf.to_string());
        }
        if let Some(fps) = num_value(p, "fps") {
            args.push("-r".into());
            args.push(fps.to_string());
        }
    }
    args.push(output.into());
    args
}

/// 音频转换：bitrate / sampleRate / channels
pub fn build_audio_args(input: &str, output: &str, params: Option<&Params>) -> Vec<String> {
    let mut args: Vec<String> = vec!["-y".into(), "-i".into(), input.into()];
    if let Some(p) = params {
        if let Some(b) = value_string(p, "bitrate") {
            args.push("-b:a".into());
            args.push(b);
        }
        if let Some(sr) = value_string(p, "sample_rate") {
            args.push("-ar".into());
            args.push(sr);
        }
        if let Some(ch) = num_value(p, "channels") {
            args.push("-ac".into());
            args.push(ch.to_string());
        }
    }
    args.push("-vn".into());
    args.push(output.into());
    args
}

/// 视频 → GIF（palette 两遍滤镜，与 electron 版一致）
pub fn build_gif_args(input: &str, output: &str, fps: f64, resolution: &str) -> Vec<String> {
    vec![
        "-y".into(),
        "-i".into(),
        input.into(),
        "-vf".into(),
        format!(
            "fps={},scale={}:flags=lanczos,split[s0][s1];[s0]palettegen[p];[s1][p]paletteuse",
            fps, resolution
        ),
        output.into(),
    ]
}

/// 提取音频（extractAudio）
pub fn build_extract_audio_args(input: &str, output: &str, params: Option<&Params>) -> Vec<String> {
    let mut args: Vec<String> = vec!["-y".into(), "-i".into(), input.into(), "-vn".into()];
    if let Some(p) = params {
        if let Some(b) = value_string(p, "bitrate") {
            args.push("-b:a".into());
            args.push(b);
        }
        if let Some(sr) = value_string(p, "sample_rate") {
            args.push("-ar".into());
            args.push(sr);
        }
    }
    args.push(output.into());
    args
}

/// 截图（extractFrame）
pub fn build_extract_frame_args(
    input: &str,
    output: &str,
    time_val: Option<&str>,
    resolution: Option<&str>,
) -> Vec<String> {
    // 输入端 seek（-ss 在 -i 前），解码定位更快且更可靠
    let mut args: Vec<String> = vec!["-y".into()];
    args.push("-ss".into());
    args.push(time_val.unwrap_or("00:00:01").to_string());
    args.push("-i".into());
    args.push(input.into());
    args.push("-vframes".into());
    args.push("1".into());
    if let Some(r) = resolution {
        args.push("-vf".into());
        args.push(format!("scale={}", r));
    }
    args.push(output.into());
    args
}

/// 压缩视频（compressVideo）
pub fn build_compress_args(input: &str, output: &str, params: Option<&Params>) -> Vec<String> {
    let mut args: Vec<String> = vec!["-y".into(), "-i".into(), input.into()];
    if let Some(p) = params {
        if let Some(crf) = num_value(p, "crf") {
            args.push("-crf".into());
            args.push(crf.to_string());
        }
        if let Some(c) = str_value(p, "codec") {
            args.push("-c:v".into());
            args.push(c);
        }
        if let Some(r) = str_value(p, "resolution") {
            args.push("-vf".into());
            args.push(format!("scale={}", r));
        }
        if let Some(b) = value_string(p, "bitrate") {
            args.push("-b:v".into());
            args.push(b);
        }
    }
    args.push("-preset".into());
    args.push("medium".into());
    args.push(output.into());
    args
}

/// 裁剪视频（trimVideo，stream copy）
pub fn build_trim_video_args(
    input: &str,
    output: &str,
    start: Option<&str>,
    end: Option<&str>,
) -> Vec<String> {
    // 输入端 seek：-ss/-to 放在 -i 之前，配合 -c copy 才能得到有效片段
    // （输出侧 seek + copy 会产生空文件）
    let mut args: Vec<String> = vec!["-y".into()];
    if let Some(s) = start {
        args.push("-ss".into());
        args.push(s.to_string());
    }
    if let Some(e) = end {
        args.push("-to".into());
        args.push(e.to_string());
    }
    args.push("-i".into());
    args.push(input.into());
    args.push("-c".into());
    args.push("copy".into());
    args.push(output.into());
    args
}

/// 裁剪音频（trimAudio，stream copy）
pub fn build_trim_audio_args(
    input: &str,
    output: &str,
    start: Option<&str>,
    end: Option<&str>,
) -> Vec<String> {
    let mut args: Vec<String> = vec!["-y".into()];
    if let Some(s) = start {
        args.push("-ss".into());
        args.push(s.to_string());
    }
    if let Some(e) = end {
        args.push("-to".into());
        args.push(e.to_string());
    }
    args.push("-i".into());
    args.push(input.into());
    args.push("-vn".into());
    args.push("-c".into());
    args.push("copy".into());
    args.push(output.into());
    args
}

/// 图片转换（convertImage）
pub fn build_image_args(input: &str, output: &str, params: Option<&Params>) -> Vec<String> {
    let mut args: Vec<String> = vec!["-y".into(), "-i".into(), input.into()];
    if let Some(p) = params {
        if let Some(q) = num_value(p, "quality") {
            // 与 electron 版一致：q = round((100 - quality)/100*31)
            let q = ((100.0 - q) / 100.0 * 31.0).round() as i32;
            args.push("-q:v".into());
            args.push(q.to_string());
        }
        if let Some(r) = str_value(p, "resolution") {
            args.push("-vf".into());
            args.push(format!("scale={}", r));
        }
    }
    args.push(output.into());
    args
}

/// 运行 ffprobe获取媒体信息（复刻 ffprobe:getInfo）
pub fn run_ffprobe(path: &str) -> Result<Value, String> {
    let exe = crate::engines::resolve().ffprobe.clone();
    let path = path.to_owned();
    let out = std::thread::spawn(move || {
        let mut cmd = std::process::Command::new(&exe);
        cmd.args([
            "-v",
            "quiet",
            "-print_format",
            "json",
            "-show_format",
            "-show_streams",
            &path,
        ]);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        cmd.output()
    })
    .join()
    .map_err(|e| format!("ffprobe thread join failed: {:?}", e))?
    .map_err(|e| format!("ffprobe execution failed: {}", e))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    serde_json::from_str(&stdout).or_else(|_| {
        Ok(serde_json::json!({
            "error": "parse error",
            "raw": stdout,
        }))
    })
}
// ── 取值辅助（params 是 string|number 混合 Record）─────────

/// 原样透传字符串/数字型参数（ffmpeg 接受 "2M" / "128k" 这类写法）
fn value_string(p: &Params, key: &str) -> Option<String> {
    let v = match key {
        "bitrate" => p.bitrate.as_ref(),
        "codec" => p.codec.as_ref(),
        "resolution" => p.resolution.as_ref(),
        "sample_rate" => p.sample_rate.as_ref(),
        _ => return None,
    }?;
    match v {
        serde_json::Value::String(s) => Some(s.clone()),
        serde_json::Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

fn str_value(p: &Params, key: &str) -> Option<String> {
    match key {
        "codec" => p
            .codec
            .as_ref()
            .and_then(|v| v.as_str().map(|s| s.to_string())),
        "resolution" => p
            .resolution
            .as_ref()
            .and_then(|v| v.as_str().map(|s| s.to_string())),
        _ => None,
    }
}

fn num_value(p: &Params, key: &str) -> Option<f64> {
    match key {
        "bitrate" => p.bitrate.as_ref().and_then(|v| v.as_f64()),
        "crf" => p.crf.as_ref().and_then(|v| v.as_f64()),
        "fps" => p.fps.as_ref().and_then(|v| v.as_f64()),
        "sample_rate" => p.sample_rate.as_ref().and_then(|v| v.as_f64()),
        "channels" => p.channels.as_ref().and_then(|v| v.as_f64()),
        "quality" => p.quality.as_ref().and_then(|v| v.as_f64()),
        _ => None,
    }
}

/// 时间参数透传（支持 "00:00:10" 与 10.5 两种写法）
pub fn time_string(p: &Params, key: &str) -> Option<String> {
    let v = match key {
        "start" => p.start.as_ref(),
        "end" => p.end.as_ref(),
        "time" => p.time.as_ref(),
        _ => return None,
    }?;
    match v {
        serde_json::Value::String(s) => Some(s.clone()),
        serde_json::Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

/// 校验输出路径可写（目录存在或可创建），给出友好错误而非让 ffmpeg 裸退
pub fn ensure_output_writable(output: &str) -> Result<(), String> {
    let path = std::path::Path::new(output);
    if let Some(dir) = path.parent() {
        if !dir.as_os_str().is_empty() {
            if let Err(e) = std::fs::create_dir_all(dir) {
                return Err(format!("无法创建输出目录 {}：{}", dir.display(), e));
            }
        }
    }
    Ok(())
}

// ── 单元测试：进度解析（复刻 parseFfmpegProgress 的行为验证）────

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_progress_line() {
        let line = "frame=  120 fps= 30 q=28.0 size=     256KiB time=00:00:04.00 bitrate= 524.3kbits/s speed=1.5x";
        let info = parse_ffmpeg_progress(line).unwrap();
        assert_eq!(info.percent, 0); // 无 Duration 信息时 percent 为 0
        assert_eq!(info.time, "time=00:00:04.00");
        assert_eq!(info.speed, "1.5x");
    }

    #[test]
    fn computes_percent_from_duration() {
        let line = "size=    1024KiB time=00:00:30.00 bitrate=  100.0kbits/s speed=2.0x";
        // 拼一个带 Duration 的完整行
        let full = format!(
            "  Duration: 00:01:00.00, start: 0.000000, bitrate: 100 kb/s\n{}",
            line
        );
        let info = parse_ffmpeg_progress(&full).unwrap();
        assert_eq!(info.percent, 50);
        assert_eq!(info.speed, "2.0x");
    }

    #[test]
    fn caps_percent_at_100() {
        let full = format!(
            "  Duration: 00:00:10.00, start: 0.000000\nsize=    512KiB time=00:00:59.50 bitrate=  100.0kbits/s speed=3.1x"
        );
        let info = parse_ffmpeg_progress(&full).unwrap();
        assert_eq!(info.percent, 100);
    }

    #[test]
    fn ignores_non_progress_lines() {
        assert!(parse_ffmpeg_progress("Press [q] to quit").is_none());
        assert!(parse_ffmpeg_progress("").is_none());
    }

    #[test]
    fn builds_video_args_with_params() {
        let params = Params {
            codec: Some(serde_json::Value::String("libx264".into())),
            bitrate: Some(serde_json::Value::Number(2000.into())),
            resolution: Some(serde_json::Value::String("1280:-1".into())),
            crf: None,
            fps: None,
            sample_rate: None,
            channels: None,
            quality: None,
            start: None,
            end: None,
            time: None,
            toc: None,
            hwaccel: None,
        };
        let args = build_video_args("in.mp4", "out.mkv", Some(&params));
        assert_eq!(
            args,
            vec![
                "-y",
                "-i",
                "in.mp4",
                "-c:v",
                "libx264",
                "-preset",
                "veryfast",
                "-b:v",
                "2000",
                "-vf",
                "scale=1280:-1",
                "out.mkv"
            ]
        );
    }

    #[test]
    fn gif_filter_chain_matches_electron_version() {
        let args = build_gif_args("in.mp4", "out.gif", 10.0, "480:-1");
        assert!(args.contains(
            &"fps=10,scale=480:-1:flags=lanczos,split[s0][s1];[s0]palettegen[p];[s1][p]paletteuse"
                .to_string()
        ));
    }
}
