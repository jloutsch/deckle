// SPDX-License-Identifier: GPL-3.0-or-later
import { invoke } from "./transport";
import type { PenPhoto } from "./types";

export const widths = { full: "100%", column: "50%", inset: "33%" };
export const shapes = { original: "auto", wide: "16/9", square: "1", portrait: "4/5" };
export function placePhotos(count: number, paragraphs: number) {
  return Array.from({ length: count }, (_, i) => Math.ceil(i * paragraphs / count));
}

// Keep each manuscript within the web command limit, including three pictures and text.
// Canvas also flattens transparent pixels onto paper and removes source metadata.
export async function importPhoto(file: File | string): Promise<PenPhoto> {
  const image = new Image();
  let url: string;
  if (typeof file === "string") {
    url = "data:image/jpeg;base64," + await invoke<string>("pen_drop", { path: file });
  } else {
    if (!["image/jpeg", "image/png", "image/webp"].includes(file.type) || file.size > 24 * 1024 * 1024) throw Error();
    url = await new Promise<string>((resolve, reject) => {
      const reader = new FileReader();
      reader.onload = () => resolve(String(reader.result));
      reader.onerror = reject;
      reader.readAsDataURL(file);
    });
  }
  image.src = url;
  await image.decode();
  const canvas = document.createElement("canvas");
  const ctx = canvas.getContext("2d")!;
  for (const size of [2000, 1440, 1024, 720]) {
    const scale = Math.min(1, size / Math.max(image.naturalWidth, image.naturalHeight));
    canvas.width = Math.max(1, Math.round(image.naturalWidth * scale));
    canvas.height = Math.max(1, Math.round(image.naturalHeight * scale));
    ctx.fillStyle = "#fff";
    ctx.fillRect(0, 0, canvas.width, canvas.height);
    ctx.drawImage(image, 0, 0, canvas.width, canvas.height);
    const jpeg = canvas.toDataURL("image/jpeg", size === 720 ? .68 : .85).split(",")[1];
    if (jpeg && jpeg.length <= 440000) return { jpeg, caption: "", credit: "", alt: "", shape: "original", width: null, x: 50, y: 50 };
  }
  throw Error();
}
