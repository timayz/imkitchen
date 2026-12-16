import { hostProps, pageParams } from '../device.js';
import { en, type MessageKey } from './en.js';
import { fr } from './fr.js';

export type { MessageKey };

export type Locale = 'en' | 'fr';

/** The languages the app speaks, each as its own speakers name it. */
export const LOCALES: Record<Locale, string> = { en: 'English', fr: 'Français' };

/** `tag` when it is a language the app speaks. */
export function spoken(tag: string | null | undefined): Locale | undefined {
  return tag === 'en' || tag === 'fr' ? tag : undefined;
}

/** What the user chose in their settings, as the session of this bundle says. */
let chosen: Locale | undefined;

/**
 * Sets the language the user chose to read, on every device they sign in
 * on; `null` when they chose none, or when nobody is signed in.
 */
export function speak(language: Locale | null | undefined): void {
  chosen = language ?? undefined;
}

/**
 * The language the user chose, when they chose one: what the session says,
 * and until it is read what the container was opened with (`lang`, see
 * `scheme` in src/lib/nav.ts).
 */
export function chosenLocale(): Locale | undefined {
  return chosen ?? spoken(pageParams().lang);
}

/** The app's language for the OS one: French for any `fr-*`, else English. */
export function deviceLocale(): Locale {
  const lang = (hostProps().language || 'en').toLowerCase();
  return lang.startsWith('fr') ? 'fr' : 'en';
}

/** The language the app is read in: the one the user chose, else the device's. */
export function locale(): Locale {
  return chosenLocale() ?? deviceLocale();
}

const tables: Record<Locale, Record<MessageKey, string>> = { en, fr };

/** The message in the user's language, `%{name}` replaced from `vars`. */
export function t(key: MessageKey, vars: Record<string, string | number> = {}): string {
  let text: string = tables[locale()][key] ?? en[key] ?? key;
  for (const [name, value] of Object.entries(vars)) {
    text = text.split(`%{${name}}`).join(String(value));
  }
  return text;
}
