/** Show a page of the web to the person and take it as it is shown. */
export interface OpenRequest {
  /** The address of the page to show, http or https. */
  url: string;
  /** What the button that takes the page says. Empty for a page to read: there is no such button. */
  doneLabel: string;
  /** What the button that leaves without taking it says. */
  cancelLabel: string;
  /** A line said above the page: what to do there. */
  hint?: string;
  /** The most the page may weigh, in bytes of UTF-8. */
  maxBytes: number;
}

export interface OpenResponse {
  /** `false` when the person left without taking the page. */
  taken: boolean;
  /** The page weighs more than `maxBytes`: it is not handed over. */
  tooLarge?: boolean;
  /** The address the page was shown at. */
  url?: string;
  html?: string;
}

declare function open(params: OpenRequest, callback: (result: OpenResponse) => void): void;

/** Fetch a picture the way the web view fetches those of a page it shows. */
export interface PictureRequest {
  /** The address of the picture, http or https. */
  url: string;
  /** The most the picture may weigh, in bytes. */
  maxBytes: number;
}

export interface PictureResponse {
  /** `false` when its site did not give it, or when it weighs more than `maxBytes`. */
  had: boolean;
  /** The file, base64-encoded. */
  base64?: string;
  /** What its site says it is. */
  mimeType?: string;
}

declare function picture(params: PictureRequest, callback: (result: PictureResponse) => void): void;
