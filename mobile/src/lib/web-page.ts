import { type WebPage, open } from 'sparkling-web-page';

import { WWW_URL } from './config.js';
import { locale, t } from './i18n/index.js';

export type { WebPage };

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

/**
 * The address of the help: a page of www, which has its pages under the
 * language they are in and speaks those the app does.
 */
export function helpUrl(): string {
  return `${WWW_URL}/${locale()}/help`;
}
