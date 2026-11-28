/** Secrets in the Android Keystore and the iOS Keychain. */
export interface GetRequest {
  key: string;
}

export interface GetResponse {
  found: boolean;
  value?: string;
}

export interface SetRequest {
  key: string;
  value: string;
}

export interface SetResponse {
  ok: boolean;
}

export interface RemoveRequest {
  key: string;
}

export interface RemoveResponse {
  ok: boolean;
}

declare function get(params: GetRequest, callback: (result: GetResponse) => void): void;
declare function set(params: SetRequest, callback: (result: SetResponse) => void): void;
declare function remove(params: RemoveRequest, callback: (result: RemoveResponse) => void): void;
