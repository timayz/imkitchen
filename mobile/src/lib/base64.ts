const ALPHABET = 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/';

/** The six bits each character stands for, by its code; -1 for any other. */
const SEXTETS = new Int8Array(128).fill(-1);
for (let index = 0; index < ALPHABET.length; index++) SEXTETS[ALPHABET.charCodeAt(index)] = index;

/**
 * The bytes `text` holds in base64, padded or not. The Lynx runtime has no
 * `atob`: a picture comes from the host as text and goes to the api as
 * bytes. Throws on a character base64 does not have.
 */
export function decodeBase64(text: string): ArrayBuffer {
  let length = text.length;
  while (length > 0 && text.charCodeAt(length - 1) === 61 /* = */) length--;
  if (length % 4 === 1) throw new Error('base64: a character is missing');

  const bytes = new Uint8Array(Math.floor((length * 3) / 4));
  let held = 0;
  let bits = 0;
  let at = 0;
  for (let index = 0; index < length; index++) {
    const code = text.charCodeAt(index);
    const sextet = code < 128 ? SEXTETS[code]! : -1;
    if (sextet < 0) throw new Error(`base64: unexpected character at ${index}`);
    held = (held << 6) | sextet;
    bits += 6;
    if (bits >= 8) {
      bits -= 8;
      bytes[at++] = (held >> bits) & 0xff;
    }
  }
  return bytes.buffer;
}
