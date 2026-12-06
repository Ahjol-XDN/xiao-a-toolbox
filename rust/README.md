# 小A万能转换工具箱 RS 🔄

> Tauri 2 + Rust 重写版 — 完全本地运行，拖拽即用，隐私无忧。
> 基于 [FFmpeg](https://ffmpeg.org) 与 [Pandoc](https://pandoc.org) 外部引擎，前端复用原项目 React 组件。

## 与 Electron 版的关系

本目录是原项目（已删除的 Electron 实现）的重写分支：

| 维度 | Electron 版（已移除） | RS 版（本目录） |
|---|---|---|
| 后端 | Node.js (Electron) | Rust (Tauri 2) |
| 前端 | React 19 + Vite | **同一套组件，零改动** |
| 壳体积 | ~150 MB | **6.1 MB**（+引擎） |
| 批量转换 | 串行 | **信号量并发（2 任务）** |
| 取消 | 仅 ffmpeg 单进程 | **任意任务可取消** |
| 前端分发 | 依赖打包的 dev server | **前端内嵌二进制**（tauri.localhost） |

前端通过 `src/shim/electronAPI.ts` 适配层调用 Tauri 命令，命令名与原 Electron IPC 一一对应。

## 功能（均已端到端验证）

- 🎬 视频：格式转换 / 压缩 / 裁剪 / 转 GIF / 截图
- 🎵 音频：格式转换 / 合并 / 裁剪
- 📄 文档：DOCX / PDF / Markdown / HTML / TXT / RTF / EPUB 互转（Pandoc）
- 🖼️ 图片：PNG / JPG / WebP / BMP / TIFF 互转
- 📑 PDF：合并 / 按页码拆分（lopdf，纯 Rust）
- 🚀 批量：多文件拖拽，并发处理
- 🌐 中英双语界面 + 明暗主题

## 开发

```powershell
# 前置：Rust stable、Node 22+
cd rust/web
npm install

# 构建（前端内嵌进二进制，直接跑 exe 即可，无需 dev server）
.\build-portable.ps1 -Clean        # 完整便携包
# 或手动：
cd web && npm run build
cd ../src-tauri && cargo build --release
```

> ⚠️ 重要：`Cargo.toml` 的 `[features] default = ["custom-protocol"]` 必须保留。
> 否则 `cargo build` 的产物会退回加载 `http://localhost:1420`（devUrl），窗口显示“无法访问此页面”。

## 引擎准备

FFmpeg / Pandoc 引擎**不入库**（体积原因）。首次使用前任选其一：

1. `.\download-engines.ps1`（FFmpeg 走 npmmirror CDN，国内快；自动回退 GitHub）
2. 手动放置到 `src-tauri/resources/engines/`
   - `engines/ffmpeg/bin/ffmpeg.exe` + `ffprobe.exe`
   - `engines/pandoc/pandoc.exe`
3. 安装到系统 PATH（程序自动探测）

便携包布局：`engines/` 与 exe 同级（`build-portable.ps1` 自动完成）。

## 排障

```powershell
# 引擎解析检查（CI / 排障）
.\target\release\xiao-a-toolbox-rs.exe --engine-check

# 无头转换自检（与 UI 完全相同的转换路径）
.\target\release\xiao-a-toolbox-rs.exe --selftest input.mp4 output.mkv

# panic 日志：%TEMP%\xiaoa-panic.log
```

## 技术栈

| 组件 | 技术 | 用途 |
|---|---|---|
| 宿主 | Tauri 2 | WebView2 原生壳 |
| 后端 | Rust 2021 | 命令层 / 引擎调度 |
| 进程管理 | tokio | 异步 ffmpeg/pandoc 进程 |
| PDF | lopdf | 合并/拆分（替代 pdf-lib） |
| 前端 | React 19 + Vite | 复用原项目组件 |
| 适配层 | Tauri invoke/listen | 复刻 electronAPI 契约 |

## 实现要点

- **进度事件**：ffmpeg 用 `\r` 刷新进度行，必须按块读取并同时按 `\r`/`\n` 切分；`Duration` 只出现在文件头行，需跨行持有。
- **拖拽**：Tauri 拦截系统拖放，HTML5 drop 拿不到真实路径，改用 `getCurrentWebview().onDragDropEvent()`。
- **权限**：`capabilities/default.json` 必须包含 `core:event:default`，否则前端 `listen()` 被静默拒绝（自定义命令不受 ACL 限制，容易漏配）。
- **参数透传**：码率（"2M"）、采样率（"44100"）、时间（"00:00:10"）按字符串原样透传给 ffmpeg，不能只解析数字。

## 目录结构

```
rust/
├── web/                 # React 前端（src/ 原样复用 + shim/ 适配层）
├── src-tauri/           # Rust 后端
│   ├── capabilities/    # Tauri 2 权限配置
│   └── src/
│       ├── main.rs      # 入口 + 命令注册 + 诊断模式
│       ├── commands.rs  # 26 个 Tauri 命令（对应原 IPC）
│       ├── ffmpeg.rs    # 进程运行/进度解析/参数构建
│       ├── engines.rs   # 引擎探测（复刻 engines.ts）
│       ├── pdf.rs       # lopdf 合并/拆分
│       ├── store.rs     # config/history JSON 存储
│       └── models.rs    # 共享数据模型
├── build-portable.ps1   # 打包脚本
└── download-engines.ps1 # 引擎下载（npmmirror + GitHub 回退）
```

## 许可证

[MIT](https://github.com/Ahjol-XDN/xiao-a-toolbox/blob/main/LICENSE)
