import type { Locale } from '../i18n/index.js';
import { currentSession, saveSession } from '../session.js';
import { command, read } from './client.js';
import type { Typed } from './recipes.js';

/**
 * The settings of the user (`/v1/settings/*`): how their list is generated,
 * and the language they read. They are the api's, one set per user: what is
 * set here is set on every device they sign in on. A user who set nothing
 * has the defaults.
 */

/** What the meals of a generated list are drawn from. */
export const SOURCES = ['plats_and_recipes', 'plats', 'recipes'] as const;

export type Sources = (typeof SOURCES)[number];

/** How the list is generated. */
export interface ListSettings {
  /** How many people the list is cooked for. */
  servings: number;
  /** How many meals a generated list holds. */
  meals: number;
  sources: Sources;
}

export interface Settings {
  list: ListSettings;
  /** Left out for the language of the device the user is on. */
  language?: string;
}

/** What setting the list takes: its numbers as they were typed. */
export interface ListBody {
  servings: Typed | undefined;
  meals: Typed | undefined;
  sources: Sources;
}

export function getSettings(): Promise<Settings> {
  return read<Settings>(['settings']);
}

/** Sets how the list is generated, as a whole: the next one follows. */
export function setList(body: ListBody): Promise<void> {
  return command('PUT', ['settings', 'list'], body);
}

/**
 * Keeps the language the settings say with the session of this device: the
 * app is read in it at once, and from its next start on.
 */
export async function keepLanguage(language: Locale | undefined): Promise<void> {
  const held = currentSession();
  if (!held || held.language === language) return;
  await saveSession({ ...held, language });
}

/**
 * Sets the language the user reads, on every device they sign in on; `null`
 * for each device to go by its own.
 */
export async function setLanguage(language: Locale | null): Promise<void> {
  await command('PUT', ['settings', 'language'], language ? { language } : {});
  // Set at the api: a store that cannot be written only costs the next start.
  await keepLanguage(language ?? undefined).catch(() => {});
}
