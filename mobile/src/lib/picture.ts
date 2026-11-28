import { type Picture, choose } from 'sparkling-picture';

export type { Picture };

/** The api keeps 1200 pixels at most: a little more, for it to scale down. */
const MAX_SIZE = 1600;
const QUALITY = 85;

/**
 * Lets the user choose one picture with the photo picker of the system
 * (methods/picture): a JPEG small enough to upload, `null` when they left
 * the picker without choosing.
 */
export function choosePicture(): Promise<Picture | null> {
  return new Promise((resolve, reject) => {
    choose({ maxSize: MAX_SIZE, quality: QUALITY }, (res) => {
      if (res.code === 1) resolve(res.picture);
      else reject(new Error(`picture, choosing: ${res.msg}`));
    });
  });
}

/** What an `<image>` shows of a picture that is not uploaded yet. */
export function dataUrl(picture: Picture): string {
  return `data:${picture.mimeType};base64,${picture.base64}`;
}
