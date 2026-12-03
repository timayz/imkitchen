import { API_BASE_URL } from '../config.js';
import { decodeBase64 } from '../base64.js';
import type { Picture } from '../picture.js';
import { command, create, read, upload } from './client.js';

/**
 * The recipes of the user (`/v1/recipes/*`): theirs alone, written by hand
 * or imported from a page of the web. Once it is there, nothing tells an
 * imported recipe from a written one.
 *
 * One recipe reads as the last command left it. The list follows a moment
 * later.
 */

/** One size of a picture. */
export interface ImageFile {
  /** Its address, from the root of the api: see `imageUrl`. */
  url: string;
  width: number;
  height: number;
}

/** The picture a recipe or one of its steps shows, in the two sizes the api keeps it in. */
export interface RecipeImage {
  /** For lists and cards: 400 pixels on its longest side at most. */
  small: ImageFile;
  /** For the recipe itself: 1200 pixels on its longest side at most. */
  large: ImageFile;
}

/** What a recipe takes of one thing. */
export interface Ingredient {
  name: string;
  /** Left out when the recipe does not say ("salt"). */
  quantity?: number;
  /** What `quantity` counts ("g"); left out for the thing itself ("2 eggs"). */
  unit?: string;
  /**
   * What is said of it beside its name ("finely chopped"): shown next to
   * it, no part of what the groceries know it by. Left out when nothing is.
   */
  note?: string;
}

/** One step of a recipe. */
export interface Instruction {
  text: string;
  /** The minutes to wait once the step is done, when there is something to wait for. */
  timer_minutes?: number;
  /**
   * Which of the ingredients of the recipe the step uses, as their places
   * in `ingredients` (from 0): those it names, as the api works it out.
   * Left out when it names none.
   */
  ingredients?: number[];
  /** The picture shown with the step, when it has one. */
  image?: RecipeImage;
  /**
   * What the recipe knows that picture by: sent back with the step when
   * the recipe is rewritten, the step keeps its picture, wherever it then
   * stands among the steps.
   */
  image_id?: string;
}

/** What the list shows of a recipe. Times are minutes, 0 when it says none. */
export interface RecipeSummary {
  id: string;
  title: string;
  description?: string;
  prep_minutes: number;
  cook_minutes: number;
  servings: number;
  image?: RecipeImage;
  /** Unix seconds. */
  created_at: number;
  updated_at: number;
}

/** A dish (a "plat" to the api) as a recipe it is made of names it. */
export interface PlatName {
  id: string;
  name: string;
}

export interface Recipe extends RecipeSummary {
  ingredients: Ingredient[];
  /** The steps, in the order they are made. */
  instructions: Instruction[];
  /**
   * The dishes it is part of, the oldest first, a moment behind the
   * commands. Only reading the recipe says them: what writes one leaves
   * them out.
   */
  plats?: PlatName[];
}

/** What a list shows of `recipe`, and no more. */
export function summaryOf(recipe: RecipeSummary): RecipeSummary {
  const { id, title, description, prep_minutes, cook_minutes, servings, image } = recipe;
  const { created_at, updated_at } = recipe;
  return {
    id,
    title,
    description,
    prep_minutes,
    cook_minutes,
    servings,
    image,
    created_at,
    updated_at,
  };
}

/** A page of the list, the most recent first. */
export interface RecipePage {
  recipes: RecipeSummary[];
  /** What `after` takes to read the page that follows; left out on the last one. */
  next?: string;
}

/**
 * A number as it is sent: the one that was typed, or what was typed when it
 * is not one, for the api to refuse.
 */
export type Typed = number | string;

/** Everything a recipe says: what writing one and rewriting one take. */
export interface RecipeBody {
  title: string;
  description: string;
  ingredients: { name: string; quantity?: Typed; unit: string }[];
  /** A step keeps the picture it had by saying its `image_id` again. */
  instructions: { text: string; timer_minutes?: Typed; image_id?: string }[];
  prep_minutes?: Typed;
  cook_minutes?: Typed;
  servings?: Typed;
}

/** Where `file` is fetched from: its address needs no token. */
export function imageUrl(file: ImageFile): string {
  return `${API_BASE_URL}${file.url}`;
}

/**
 * A page of the recipes `q` is found in, all of them without it. With
 * `in_plat`, only those a dish is made of (`true`) or those that are in
 * none (`false`), as the list of the dishes knows them: a moment behind.
 */
export function listRecipes(
  asked: { q?: string; after?: string; in_plat?: boolean } = {}
): Promise<RecipePage> {
  return read<RecipePage>(['recipes'], {
    q: asked.q,
    after: asked.after,
    in_plat: asked.in_plat === undefined ? undefined : String(asked.in_plat),
  });
}

export function getRecipe(id: string): Promise<Recipe> {
  return read<Recipe>(['recipes', id]);
}

export function createRecipe(body: RecipeBody): Promise<Recipe> {
  return create<Recipe>(['recipes'], body);
}

/** Sets the recipe to what `body` says, as a whole. */
export function editRecipe(id: string, body: RecipeBody): Promise<void> {
  return command('PUT', ['recipes', id], body);
}

export function deleteRecipe(id: string): Promise<void> {
  return command('DELETE', ['recipes', id]);
}

/** A picture a page gives its recipe that the import did not have. */
export interface PictureLeft {
  /** Where the page says it is. */
  url: string;
  /** The step it is the picture of, from 0; the recipe's own has none. */
  instruction?: number;
}

/** A recipe just imported, and what of its page the api could not have. */
export interface ImportedRecipe extends Recipe {
  /** The pictures their site did not answer the api with; left out when it had them all. */
  pictures_left?: PictureLeft[];
}

/** How long an import may take: the api fetches the page, then its picture. */
const IMPORT_TIMEOUT_MS = 60_000;

/** What the api refuses an import with when it could not read the page itself. */
export const PAGE_UNREACHABLE = 'page_unreachable';

/**
 * Makes a recipe of the user out of the one the page at `url` holds. The
 * api fetches the page, unless it is sent along as `html`: the page as the
 * person was shown it (`showPage`), which is the way in for a site that
 * only answers the browsers of people. The api then fetches no page; the
 * pictures it could not have either are named in `pictures_left`.
 */
export function importRecipe(url: string, html?: string): Promise<ImportedRecipe> {
  const body = { url: url.trim(), html };
  return create<ImportedRecipe>(['recipes', 'import'], body, IMPORT_TIMEOUT_MS);
}

/** What is sent of a picture: the file, and what it says it is. */
export type PictureFile = Pick<Picture, 'base64' | 'mimeType'>;

/** Gives the recipe `picture`, in place of the one it showed. */
export function setRecipeImage(id: string, picture: PictureFile): Promise<void> {
  return upload(['recipes', id, 'image'], decodeBase64(picture.base64), picture.mimeType);
}

export function removeRecipeImage(id: string): Promise<void> {
  return command('DELETE', ['recipes', id, 'image']);
}

/**
 * Gives the step at `index` of the recipe (from 0, as the recipe stands)
 * `picture`, in place of the one it showed. A step loses its picture by
 * being rewritten without its `image_id`.
 */
export function setStepImage(id: string, index: number, picture: PictureFile): Promise<void> {
  const step = ['recipes', id, 'instructions', String(index), 'image'];
  return upload(step, decodeBase64(picture.base64), picture.mimeType);
}
