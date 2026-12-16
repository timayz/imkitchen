import { type WebPage, type WebPicture, open, picture } from 'sparkling-web-page';

import { WWW_URL } from './config.js';
import { locale, t } from './i18n/index.js';

export type { WebPage, WebPicture };

/**
 * The most a page sent to the api may weigh, in bytes: the bound the api
 * holds the `html` of an import to (`PAGE_MAX` in api/src/recipes/import.rs).
 */
export const PAGE_MAX_BYTES = 4 * 1024 * 1024;

/** The page the person was shown weighs more than the api takes. */
export class PageTooHeavy extends Error {
  constructor() {
    super(`the page weighs more than ${PAGE_MAX_BYTES} bytes`);
    this.name = 'PageTooHeavy';
  }
}

/**
 * Shows the page at `url` to the person in a web view (methods/web-page),
 * where they pass whatever its site asks of a browser, and answers the page
 * as it was shown when they said it is the one: `null` when they left it.
 * Rejects with `PageTooHeavy` for a page past `PAGE_MAX_BYTES`.
 */
export function showPage(url: string): Promise<WebPage | null> {
  return new Promise((resolve, reject) => {
    open(
      {
        url,
        doneLabel: t('import.page.done'),
        cancelLabel: t('common.cancel'),
        hint: t('import.page.hint'),
        maxBytes: PAGE_MAX_BYTES,
      },
      (res) => {
        if (res.code !== 1) reject(new Error(`web page, showing: ${res.msg}`));
        else if (res.tooLarge) reject(new PageTooHeavy());
        else resolve(res.page);
      }
    );
  });
}

/** The most a picture fetched by the web view may weigh, in bytes. */
const PICTURE_MAX_BYTES = 4 * 1024 * 1024;

/**
 * The picture at `url`, fetched by the web view the person was shown a page
 * of its site in: a site that refuses its pages to the api refuses its
 * pictures too. `null` when it was not had, whatever the reason: a recipe
 * goes without.
 */
export function pagePicture(url: string): Promise<WebPicture | null> {
  return new Promise((resolve) => {
    try {
      picture({ url, maxBytes: PICTURE_MAX_BYTES }, (res) => resolve(res.picture));
    } catch {
      resolve(null);
    }
  });
}

/**
 * Shows the page at `url` to the person, to read: they leave it when they
 * are done, and nothing is taken from it.
 */
export function readPage(url: string): Promise<void> {
  return new Promise((resolve, reject) => {
    open({ url, doneLabel: '', cancelLabel: t('common.back'), maxBytes: PAGE_MAX_BYTES }, (res) => {
      if (res.code !== 1) reject(new Error(`web page, showing: ${res.msg}`));
      else resolve();
    });
  });
}

/** The pages of www the app shows: the help, and what the stores ask an app to link to. */
export type WwwPage = 'help' | 'privacy' | 'terms';

/**
 * The address of a page of www, which has its pages under the language they
 * are in and speaks those the app does.
 */
export function wwwUrl(page: WwwPage): string {
  return `${WWW_URL}/${locale()}/${page}`;
}

/** The address of the help. */
export function helpUrl(): string {
  return wwwUrl('help');
}

/** Shows a page of www to the person, to read; one that cannot be shown is not said. */
export function readWww(page: WwwPage): void {
  void readPage(wwwUrl(page)).catch(() => undefined);
}
