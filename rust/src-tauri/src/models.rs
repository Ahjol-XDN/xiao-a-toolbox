//! 共享数据模型：与前端 shim / preload.ts 的接口契约一一对应。

use serde::{Deserialize, Serialize};

/// 与 preload.ts 的 ConvertOptions 一致
#[derive(Debug, Clone, Deserialize)]
pub struct ConvertOptions {
    pub input_path: String,
    pub output_path: String,
    pub format: String,
    #[serde(default)]
    pub params: Option<Params>,
}

/// 与 preload.ts 的 params 一致：Record<string, string | number>
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct Params {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bitrate: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resolution: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub codec: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub crf: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fps: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sample_rate: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channels: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quality: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub time: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub toc: Option<bool>,
}

impl Params {
    /// 按需取值，容忍 string / number 两种前端传法
    pub fn get_str(&self, key: &str) -> Option<String> {
        match key {
            "bitrate" => self.bitrate.as_ref().and_then(|v| v.as_str().map(|s| s.to_string())),
            "resolution" => self.resolution.as_ref().and_then(|v| v.as_str().map(|s| s.to_string())),
            "codec" => self.codec.as_ref().and_then(|v| v.as_str().map(|s| s.to_string())),
            _ => None,
        }
    }

    pub fn get_num(&self, key: &str) -> Option<f64> {
        match key {
            "bitrate" | "crf" | "fps" => {
                self.bitrate
                    .as_ref()
                    .or(self.crf.as_ref())
                    .or(self.fps.as_ref())
                    .and_then(|v| v.as_f64())
            }
            _ => None,
        }
    }
}

/// 与 preload.ts 的 ProgressInfo 一致；task_id 用于并发批量时区分任务
#[derive(Debug, Clone, Serialize)]
pub struct ProgressInfo {
    pub percent: u32,
    pub time: String,
    pub speed: String,
    pub raw: String,
}

/// 与 preload.ts 的 EngineStatus 一致
#[derive(Debug, Clone, Serialize)]
pub struct EngineStatus {
    pub ffmpeg: bool,
    pub pandoc: bool,
    pub libreoffice: bool,
    pub paths: std::collections::HashMap<String, String>,
}
