/**
 * electronAPI → Tauri 适配层
 *
 * 现有前端组件全部通过 window.electronAPI.* 调用后端，
 * 这里用 Tauri 的 invoke/listen 实现同名方法，
 * 使 6 个页面组件无需任何改动即可运行在 Tauri 2 宿主上。
 */
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

/** Electron 风格命令名 → Rust 命令名（snake_case） */
const COMMAND: Record<string, string> = {
  "dialog:openFile": "dialog_open_file",
  "dialog:openDirectory": "dialog_open_directory",
  "dialog:saveFile": "dialog_save_file",
  "config:get": "config_get",
  "config:set": "config_set",
  "history:get": "history_get",
  "history:add": "history_add",
  "history:clear": "history_clear",
  "app:notify": "app_notify",
  "ffprobe:getInfo": "ffprobe_get_info",
  "ffmpeg:convertVideo": "ffmpeg_convert_video",
  "ffmpeg:convertAudio": "ffmpeg_convert_audio",
  "ffmpeg:convertVideoToGif": "ffmpeg_convert_video_to_gif",
  "ffmpeg:extractAudio": "ffmpeg_extract_audio",
  "ffmpeg:extractFrame": "ffmpeg_extract_frame",
  "ffmpeg:compressVideo": "ffmpeg_compress_video",
  "ffmpeg:trimVideo": "ffmpeg_trim_video",
  "ffmpeg:trimAudio": "ffmpeg_trim_audio",
  "ffmpeg:audioMerge": "ffmpeg_audio_merge",
  "ffmpeg:convertImage": "ffmpeg_convert_image",
  "convert:document": "pandoc_convert_document",
  "pdf:merge": "pdf_merge",
  "pdf:split": "pdf_split",
  "batch:convert": "batch_convert",
  "app:getEngines": "app_get_engines",
  "convert:cancel": "convert_cancel",
};

type ProgressInfo = {
  percent: number;
  time: string;
  fps?: number;
  speed?: string;
  raw: string;
};

function call(command: string, args?: Record<string, unknown>) {
  return invoke(command, args);
}

export function installElectronApiShim(): void {
  const api = {
    openFile: (filters?: { name: string; extensions: string[] }[]) =>
      call("dialog_open_file", { options: { filters } }),
    openDirectory: () => call("dialog_open_directory"),
    saveFile: (options?: { filters?: { name: string; extensions: string[] }[]; defaultPath?: string }) =>
      call("dialog_save_file", { options }),
    getConfig: (key?: string) => call("config_get", { key }),
    setConfig: (key: string, value: unknown) => call("config_set", { key, value }),
    getHistory: () => call("history_get"),
    addHistory: (entry: Record<string, unknown>) => call("history_add", { entry }),
    clearHistory: () => call("history_clear"),
    notify: (title: string, body: string) => call("app_notify", { title, body }),
    getMediaInfo: (path: string) => call("ffprobe_get_info", { path }),
    convertVideo: (opts: Record<string, unknown>) => call("ffmpeg_convert_video", { opts }),
    convertAudio: (opts: Record<string, unknown>) => call("ffmpeg_convert_audio", { opts }),
    convertVideoToGif: (opts: Record<string, unknown>) => call("ffmpeg_convert_video_to_gif", { opts }),
    extractAudio: (opts: Record<string, unknown>) => call("ffmpeg_extract_audio", { opts }),
    extractFrame: (opts: Record<string, unknown>) => call("ffmpeg_extract_frame", { opts }),
    compressVideo: (opts: Record<string, unknown>) => call("ffmpeg_compress_video", { opts }),
    trimVideo: (opts: Record<string, unknown>) => call("ffmpeg_trim_video", { opts }),
    trimAudio: (opts: Record<string, unknown>) => call("ffmpeg_trim_audio", { opts }),
    audioMerge: (opts: Record<string, unknown>) => call("ffmpeg_audio_merge", { opts }),
    convertDocument: (opts: Record<string, unknown>) => call("pandoc_convert_document", { opts }),
    convertImage: (opts: Record<string, unknown>) => call("ffmpeg_convert_image", { opts }),
    pdfMerge: (opts: Record<string, unknown>) => call("pdf_merge", { opts }),
    pdfSplit: (opts: Record<string, unknown>) => call("pdf_split", { opts }),
    batchConvert: (tasks: Record<string, unknown>[]) => call("batch_convert", { tasks }),
    getEngines: () => call("app_get_engines"),
    onProgress: (callback: (info: ProgressInfo) => void) => {
      let unlisten: UnlistenFn | null = null;
      listen<ProgressInfo>("progress", (event) => callback(event.payload)).then(
        (u) => {
          unlisten = u;
        },
      );
      return () => unlisten?.();
    },
    cancelConvert: () => call("convert_cancel"),
  };

  (window as unknown as { electronAPI: typeof api }).electronAPI = api;
}

export type ElectronApiShim = typeof api;
