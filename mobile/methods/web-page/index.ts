import * as sparklingMethod from 'sparkling-method'

interface Pipe {
  call(method: string, params: unknown, callback: (v: unknown) => void): void
}

// `sparkling-method` is typed as CommonJS, so its default export is reachable
// either as the namespace itself (bundler interop) or as `.default`.
const pipe: Pipe = (sparklingMethod as unknown as { default?: Pipe }).default ?? (sparklingMethod as unknown as Pipe)

export interface OpenRequest {
  /** The address of the page to show, http or https. */
  url: string
  /** What the button that takes the page says. Empty for a page to read: there is no such button. */
  doneLabel: string
  /** What the button that leaves without taking it says. */
  cancelLabel: string
  /** A line said above the page: what to do there. */
  hint?: string
  /** The most the page may weigh, in bytes of UTF-8. */
  maxBytes: number
}

/** A page as it was shown to the person. */
export interface WebPage {
  /** The address it was shown at: where the one asked for led. */
  url: string
  html: string
}

export interface OpenResponse {
  /** 1 = ok, anything else failed (see `msg`). */
  code: number
  msg: string
  /** `null` when the person left without taking the page, or when it is `tooLarge`. */
  page: WebPage | null
  /** The page weighs more than `maxBytes`: it was not handed over. */
  tooLarge: boolean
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

/** Shows the page at `url` to the person and answers it as it is shown once they say it is the one. */
export function open(params: OpenRequest, callback: (result: OpenResponse) => void): void {
  const payload = {
    url: String(params.url),
    doneLabel: String(params.doneLabel),
    cancelLabel: String(params.cancelLabel),
    hint: params.hint === undefined ? '' : String(params.hint),
    maxBytes: Number(params.maxBytes),
  }
  pipe.call('WebPage.open', payload, (v: unknown) => {
    const { code, msg, data } = unwrap<WebPage & { taken: boolean; tooLarge: boolean }>(v)
    const tooLarge = data.taken === true && data.tooLarge === true
    const page =
      data.taken === true && !tooLarge && typeof data.html === 'string'
        ? { url: typeof data.url === 'string' && data.url !== '' ? data.url : payload.url, html: data.html }
        : null
    callback({ code, msg, page, tooLarge })
  })
}

export interface PictureRequest {
  /** The address of the picture, http or https. */
  url: string
  /** The most the picture may weigh, in bytes. */
  maxBytes: number
}

/** A picture as its site gave it to the web view. */
export interface WebPicture {
  /** The file, base64-encoded (no `data:` prefix). */
  base64: string
  /** What its site says it is; empty when it says nothing. */
  mimeType: string
}

export interface PictureResponse {
  /** 1 = ok, anything else failed (see `msg`). */
  code: number
  msg: string
  /** `null` when its site did not give it, or when it weighs more than `maxBytes`. */
  picture: WebPicture | null
}

/** Fetches the picture at `url` the way the web view fetches those of a page it shows. */
export function picture(params: PictureRequest, callback: (result: PictureResponse) => void): void {
  const payload = { url: String(params.url), maxBytes: Number(params.maxBytes) }
  pipe.call('WebPage.picture', payload, (v: unknown) => {
    const { code, msg, data } = unwrap<WebPicture & { had: boolean }>(v)
    const picture =
      data.had === true && typeof data.base64 === 'string' && data.base64 !== ''
        ? { base64: data.base64, mimeType: typeof data.mimeType === 'string' ? data.mimeType : '' }
        : null
    callback({ code, msg, picture })
  })
}
