import { useCallback, useEffect, useState, type DragEvent, type ReactNode } from "react";
import { getCurrentWebview } from "@tauri-apps/api/webview";

interface Props {
  onFilesDrop: (paths: string[]) => void;
  children: ReactNode;
  className?: string;
}

export default function DropZone({ onFilesDrop, children, className = "" }: Props) {
  const [dragging, setDragging] = useState(false);

  // Tauri 会拦截系统级文件拖放，HTML5 drop 事件拿不到真实路径，
  // 必须监听 Tauri 的 onDragDropEvent（payload.paths 是完整路径）。
  useEffect(() => {
    let unlisten: (() => void) | undefined;
    let cancelled = false;

    getCurrentWebview()
      .onDragDropEvent((event) => {
        const payload = event.payload as {
          type: string;
          paths?: string[];
        };
        if (payload.type === "enter" || payload.type === "over") {
          setDragging(true);
        } else if (payload.type === "drop") {
          setDragging(false);
          const paths = payload.paths ?? [];
          if (paths.length > 0) onFilesDrop(paths);
        } else {
          setDragging(false);
        }
      })
      .then((u) => {
        if (cancelled) u();
        else unlisten = u;
      })
      .catch(() => {
        // 普通浏览器环境：没有 Tauri API，走 HTML5 回退
      });

    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, [onFilesDrop]);

  // 普通浏览器（vite dev 直接打开）的回退：仅能拿到文件名
  const hDragOver = useCallback((e: DragEvent) => {
    e.preventDefault();
    e.stopPropagation();
  }, []);
  const hDrop = useCallback(
    (e: DragEvent) => {
      e.preventDefault();
      e.stopPropagation();
      setDragging(false);
      const files = Array.from(e.dataTransfer.files);
      if (files.length > 0) onFilesDrop(files.map((f) => (f as any).path ?? f.name));
    },
    [onFilesDrop],
  );

  return (
    <div
      onDragOver={hDragOver}
      onDrop={hDrop}
      className={"relative " + className}
    >
      {dragging && (
        <div
          className="absolute inset-0 z-50 flex items-center justify-center rounded-xl backdrop-blur-sm"
          style={{ background: "rgba(0, 120, 212, 0.06)", border: "2px dashed var(--accent-dark)" }}
        >
          <div className="text-center">
            <p className="text-4xl mb-2">📥</p>
            <p className="text-base font-medium" style={{ color: "var(--accent-dark)" }}>
              释放文件以添加
            </p>
          </div>
        </div>
      )}
      {children}
    </div>
  );
}
