import * as sparklingMethod from 'sparkling-method'

interface Pipe {
  call(method: string, params: unknown, callback: (v: unknown) => void): void
}

// `sparkling-method` is typed as CommonJS, so its default export is reachable
// either as the namespace itself (bundler interop) or as `.default`.
const pipe: Pipe = (sparklingMethod as unknown as { default?: Pipe }).default ?? (sparklingMethod as unknown as Pipe)

export interface ChooseRequest {
  /** The most pixels the answer holds on its longest side. */
  maxSize: number
  /** JPEG quality, 1 to 100. */
  quality: number
}

/** The picture that was chosen, as a JPEG. */
export interface Picture {
  /** The file itself, in base64 without line breaks. */
  base64: string
  mimeType: string
  width: number
  height: number
}

export interface ChooseResponse {
  /** 1 = ok, anything else failed (see `msg`). */
  code: number
  msg: string
  /** `null` when the user left the picker without choosing. */
  picture: Picture | null
}

/**
 * Raw bridge answer: `code` 1 = ok, anything else failed (`msg`); result fields come back under `data`.
 * iOS sends no `msg`: what the method said of a failure is among the result fields, and the code tells
 * a method that failed (0) from one the host does not have (-2).
 */
function unwrap<T>(v: unknown): { code: number; msg: string; data: Partial<T> } {
  const response = v as { code?: number; msg?: string; data?: Partial<T> & { __status_message__?: string } } | null
  const code = response?.code ?? -1
  const said = response?.msg ?? response?.data?.__status_message__
  return { code, msg: code === 1 ? (said ?? 'ok') : `${said ?? 'no message'} (code ${code})`, data: response?.data ?? {} }
}

/** Opens the photo picker of the system and answers the one picture the user chose in it. */
export function choose(params: ChooseRequest, callback: (result: ChooseResponse) => void): void {
  const payload = { maxSize: Number(params.maxSize), quality: Number(params.quality) }
  pipe.call('Picture.choose', payload, (v: unknown) => {
    const { code, msg, data } = unwrap<Picture & { chosen: boolean }>(v)
    const picture =
      data.chosen === true && typeof data.base64 === 'string' && data.base64 !== ''
        ? {
            base64: data.base64,
            mimeType: data.mimeType || 'image/jpeg',
            width: Number(data.width) || 0,
            height: Number(data.height) || 0,
          }
        : null
    callback({ code, msg, picture })
  })
}
