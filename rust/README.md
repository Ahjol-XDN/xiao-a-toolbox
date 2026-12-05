# 小A万能转换工具箱 RS 🔄

> Tauri 2 + Rust 重写版 — 完全本地运行，拖拽即用，隐私无忧。
> 基于 [FFmpeg](https://ffmpeg.org) 与 [Pandoc](https://pandoc.org) 外部引擎，前端复用原项目 React 组件。

## 与 Electron 版的关系

本目录是原项目（`../xiao-a-toolbox/`）的重写分支：

| 维度 | Electron 版 | RS 版（本目录） |
|---|---|---|
| 后端 | Node.js (Electron) | Rust (Tauri 2) |
| 前端 | React 19 + Vite | **同一套组件，零改动** |
| 壳体积 | ~150 MB | ~5 MB + 引擎 |
| 批量转换 | 串行 | **信号量并发（2 任务）** |
| 取消 | 仅 ffmpeg 单进程 | **任意任务可取消** |

前端通过 `src/shim/electronAPI.ts` 适配层调用 Tauri 命令，命令名与原 Electron IPC 一一对应。

## 功能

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

# 方式一：Tauri dev（同时启动前端 + Rust，热重载）
cd ../src-tauri
cargo run

# 方式二：分别启动
# 终端 1: cd rust/web && npm run dev     # http://localhost:1420
# 终端 2: cd rust/src-tauri && cargo run
```

## 引擎准备

FFmpeg / Pandoc 引擎**不入库**（体积原因）。首次使用前：

```powershell
# 开发模式：把引擎放到 src-tauri/resources/engines/
#   engines/ffmpeg/bin/ffmpeg.exe + ffprobe.exe
#   engines/pandoc/pandoc.exe
# 或直接装到系统 PATH（程序会自动探测）

# 便携版打包前，运行（原项目脚本）：
cd ..\xiao-a-toolbox
node scripts/download-engines.js   # 下载 engines 到 rust/ 也可手动复制
```

## 打包

```powershell
cd rust
.\build-portable.ps1           # 完整版（含 pandoc）
.\build-portable.ps1 -Slim     # 精简版（仅 ffmpeg，体积更小）
```

产物：`dist/XiaoAToolboxRS-v2.1.2-{full|slim}-portable.zip`

## 技术栈

| 组件 | 技术 | 用途 |
|---|---|---|
| 宿主 | Tauri 2 | WebView2 原生壳 |
| 后端 | Rust 2021 | 命令层 / 引擎调度 |
| 进程管理 | tokio | 异步 ffmpeg/pandoc 进程 |
| PDF | lopdf | 合并/拆分（替代 pdf-lib） |
| 前端 | React 19 + Vite | 复用原项目组件 |
| 适配层 | Tauri invoke/listen | 复刻 electronAPI 契约 |

## 目录结构

```
rust/
├── web/              # React 前端（src/ 原样复用 + shim/ 适配层）
├── src-tauri/        # Rust 后端
│   └── src/
│       ├── main.rs       # 入口 + 命令注册
│       ├── commands.rs   # 24 个 Tauri 命令（对应原 24 个 IPC）
│       ├── ffmpeg.rs     # 进程运行/进度解析/参数构建
│       ├── engines.rs    # 引擎探测（复刻 engines.ts）
│       ├── pdf.rs        # lopdf 合并/拆分
│       ├── store.rs      # config/history JSON 存储
│       └── models.rs     # 共享数据模型
└── build-portable.ps1 # 打包脚本
```

## 许可证

[MIT](https://github.com/Ahjol-XDN/xiao-a-toolbox/blob/main/LICENSE)
