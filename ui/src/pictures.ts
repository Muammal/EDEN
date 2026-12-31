// Makes pictures small enough to send, and smaller still to keep with the chat.

export type Picture = { full: string; small: string };

/** More do not fit into what a free plan allows in a minute. */
export const MOST = 2;

function draw(image: ImageBitmap, longest: number, quality: number) {
  const scale = Math.min(1, longest / Math.max(image.width, image.height));
  const canvas = document.createElement("canvas");
  canvas.width = Math.max(1, Math.round(image.width * scale));
  canvas.height = Math.max(1, Math.round(image.height * scale));
  const pen = canvas.getContext("2d")!;
  // What is see-through would turn black.
  pen.fillStyle = "white";
  pen.fillRect(0, 0, canvas.width, canvas.height);
  pen.imageSmoothingQuality = "high";
  pen.drawImage(image, 0, 0, canvas.width, canvas.height);
  return canvas.toDataURL("image/jpeg", quality);
}

export async function prepare(file: Blob): Promise<Picture> {
  const image = await createImageBitmap(file);
  try {
    return { full: draw(image, 1600, 0.88), small: draw(image, 360, 0.8) };
  } finally {
    image.close();
  }
}

export const isPicture = (file: File) => file.type.startsWith("image/");

export function picturesIn(data: DataTransfer | null) {
  return [...(data?.files ?? [])].filter(isPicture);
}
