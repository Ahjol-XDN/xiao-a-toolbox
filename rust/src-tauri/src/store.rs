//! 配置与历史记录持久化（复刻 main.ts 的 config.json / history.json 逻辑）。
//!
//! 数据目录：%APPDATA%\xiao-a-toolbox-rs（与 electron 版 userData 隔离，互不干扰）

use std::fs;
use std::path::PathBuf;

use serde_json::Value;

/// 应用数据目录（%APPDATA%\xiao-a-toolbox-rs）
pub fn app_data_dir() -> PathBuf {
    if let Ok(appdata) = std::env::var("APPDATA") {
        let d = PathBuf::from(appdata).join("xiao-a-toolbox-rs");
        let _ = fs::create_dir_all(&d);
        return d;
    }
    // 非 Windows 兜底
    let d = PathBuf::from(".").join(".xiao-a-toolbox-rs");
    let _ = fs::create_dir_all(&d);
    d
}

fn read_json(path: &PathBuf) -> Value {
    match fs::read_to_string(path) {
        Ok(text) => serde_json::from_str(&text).unwrap_or(Value::Null),
        Err(_) => Value::Null,
    }
}

fn write_json(path: &PathBuf, value: &Value) -> Result<(), String> {
    let dir = path
        .parent()
        .ok_or_else(|| "无法定位数据目录".to_string())?;
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let text = serde_json::to_string_pretty(value).map_err(|e| e.to_string())?;
    fs::write(path, text).map_err(|e| e.to_string())
}

// ── config ────────────────────────────────────────────────

/// 桌面目录（兼容 OneDrive 重定向）
fn desktop_dir() -> Option<PathBuf> {
    let home = std::env::var("USERPROFILE").ok()?;
    let candidates = [
        PathBuf::from(&home).join("Desktop"),
        PathBuf::from(&home).join("OneDrive").join("Desktop"),
        PathBuf::from(&home).join("OneDrive").join("桌面"),
    ];
    for c in candidates {
        if c.is_dir() {
            return Some(c);
        }
    }
    Some(PathBuf::from(home))
}

pub fn config_get(key: Option<String>) -> Result<Value, String> {
    let path = app_data_dir().join("config.json");
    let mut cfg = read_json(&path);
    if !cfg.is_object() {
        cfg = Value::Object(Default::default());
    }
    // 默认输出目录：桌面（用户未显式配置时）
    if cfg.get("outputDir").map(|v| v.is_null()).unwrap_or(true) {
        if let Some(desktop) = desktop_dir() {
            if let Some(obj) = cfg.as_object_mut() {
                obj.insert(
                    "outputDir".into(),
                    Value::String(desktop.to_string_lossy().into_owned()),
                );
            }
        }
    }
    match key {
        Some(k) => Ok(cfg.get(&k).cloned().unwrap_or(Value::Null)),
        None => Ok(cfg),
    }
}

pub fn config_set(key: String, value: Value) -> Result<Value, String> {
    let path = app_data_dir().join("config.json");
    let mut cfg = read_json(&path);
    if cfg.is_null() {
        cfg = Value::Object(Default::default());
    }
    if let Some(obj) = cfg.as_object_mut() {
        obj.insert(key, value.clone());
    }
    write_json(&path, &cfg)?;
    Ok(value)
}

// ── history ──────────────────────────────────────────────

pub fn history_get() -> Result<Vec<Value>, String> {
    let path = app_data_dir().join("history.json");
    Ok(read_json(&path).as_array().cloned().unwrap_or_default())
}

pub fn history_add(entry: Value) -> Result<Vec<Value>, String> {
    let path = app_data_dir().join("history.json");
    let mut entries: Vec<Value> = read_json(&path).as_array().cloned().unwrap_or_default();

    let mut entry = entry;
    if let Some(obj) = entry.as_object_mut() {
        obj.insert("timestamp".into(), Value::from(now_millis()));
    }
    entries.insert(0, entry);
    if entries.len() > 100 {
        entries.truncate(100);
    }
    write_json(&path, &Value::Array(entries.clone()))?;
    Ok(entries)
}

pub fn history_clear() -> Result<Vec<Value>, String> {
    let path = app_data_dir().join("history.json");
    write_json(&path, &Value::Array(vec![]))?;
    Ok(vec![])
}

fn now_millis() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}
