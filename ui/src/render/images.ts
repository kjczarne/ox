// Vault images (and sound) as blob URLs (the core sends bytes; works in the browser and in Tauri).

import { api } from "../api";
import { onFileChange } from "../bus";

const urls = new Map<string, Promise<string>>();

export function imageUrl(path: string): Promise<string> {
  let p = urls.get(path);
  if (!p) {
    p = api.readBase64(path).then((r) => {
      const bytes = Uint8Array.from(atob(r.data), (c) => c.charCodeAt(0));
      return URL.createObjectURL(new Blob([bytes], { type: r.mime }));
    });
    urls.set(path, p);
    p.catch(() => urls.delete(path));
    const off = onFileChange(path, () => {
      off();
      const old = urls.get(path);
      urls.delete(path);
      old?.then((u) => URL.revokeObjectURL(u)).catch(() => {});
    });
  }
  return p;
}

export const AUDIO_EXT = /\.(mp3|ogg|oga|opus|wav|m4a|aac|flac)$/i;
export const IMAGE_EXT = /\.(png|jpe?g|gif|svg|webp|bmp|avif|ico)$/i;
