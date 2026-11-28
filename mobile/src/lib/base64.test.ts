import { describe, expect, it } from 'vitest';

import { decodeBase64 } from './base64.js';

function bytes(text: string): number[] {
  return Array.from(new Uint8Array(decodeBase64(text)));
}

describe('decodeBase64', () => {
  it('reads every length of padding', () => {
    expect(bytes('')).toEqual([]);
    expect(bytes('Zg==')).toEqual([102]);
    expect(bytes('Zm8=')).toEqual([102, 111]);
    expect(bytes('Zm9v')).toEqual([102, 111, 111]);
    expect(bytes('Zm9vYg==')).toEqual([102, 111, 111, 98]);
  });

  it('reads what is not padded', () => {
    expect(bytes('Zm8')).toEqual([102, 111]);
  });

  it('reads every byte', () => {
    const all = Array.from({ length: 256 }, (_, byte) => byte);
    const text = Buffer.from(all).toString('base64');
    expect(bytes(text)).toEqual(all);
    // The start of a JPEG.
    expect(bytes('/9j/4A==')).toEqual([0xff, 0xd8, 0xff, 0xe0]);
  });

  it('refuses what is not base64', () => {
    expect(() => decodeBase64('Zm9v\n')).toThrow();
    expect(() => decodeBase64('Zm9é')).toThrow();
    expect(() => decodeBase64('Z')).toThrow();
  });
});
