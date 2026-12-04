import * as sparklingMethod from 'sparkling-method'

interface Pipe {
  call(method: string, params: unknown, callback: (v: unknown) => void): void
}

// `sparkling-method` is typed as CommonJS, so its default export is reachable
// either as the namespace itself (bundler interop) or as `.default`.
const pipe: Pipe = (sparklingMethod as unknown as { default?: Pipe }).default ?? (sparklingMethod as unknown as Pipe)

export interface GetRequest {
  key: string
}

export interface GetResponse {
  /** 1 = ok, anything else failed (see `msg`). */
  code: number
  msg: string
  /** `null` when the key holds nothing. */
  value: string | null
}

export interface SetRequest {
  key: string
  value: string
}

export interface RemoveRequest {
  key: string
}

export interface DoneResponse {
  code: number
  msg: string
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

/** What `key` holds. */
export function get(params: GetRequest, callback: (result: GetResponse) => void): void {
  pipe.call('SecureStore.get', { key: String(params.key) }, (v: unknown) => {
    const { code, msg, data } = unwrap<{ found: boolean; value: string }>(v)
    callback({ code, msg, value: data.found === true && typeof data.value === 'string' ? data.value : null })
  })
}

/** Keeps `value` under `key`, in place of what it held. */
export function set(params: SetRequest, callback: (result: DoneResponse) => void): void {
  pipe.call('SecureStore.set', { key: String(params.key), value: String(params.value) }, (v: unknown) => {
    const { code, msg } = unwrap<{ ok: boolean }>(v)
    callback({ code, msg })
  })
}

/** Forgets what `key` held (no-op when it held nothing). */
export function remove(params: RemoveRequest, callback: (result: DoneResponse) => void): void {
  pipe.call('SecureStore.remove', { key: String(params.key) }, (v: unknown) => {
    const { code, msg } = unwrap<{ ok: boolean }>(v)
    callback({ code, msg })
  })
}
