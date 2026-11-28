/** Choose a picture with the photo picker of the system. */
export interface ChooseRequest {
  /** The most pixels the answer holds on its longest side. */
  maxSize: number;
  /** JPEG quality, 1 to 100. */
  quality: number;
}

export interface ChooseResponse {
  /** `false` when the user left the picker without choosing. */
  chosen: boolean;
  base64?: string;
  mimeType?: string;
  width?: number;
  height?: number;
}

declare function choose(params: ChooseRequest, callback: (result: ChooseResponse) => void): void;
