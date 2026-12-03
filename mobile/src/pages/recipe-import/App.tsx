import { useEffect, useRef, useState } from '@lynx-js/react';

import { ApiError, errorMessage, fieldMessage } from '../../lib/api/client.js';
import {
  PAGE_UNREACHABLE,
  type ImportedRecipe,
  type Recipe,
  importRecipe,
  setRecipeImage,
  setStepImage,
  summaryOf,
} from '../../lib/api/recipes.js';
import { noteChange } from '../../lib/changes.js';
import { handOver } from '../../lib/lacking.js';
import { t } from '../../lib/i18n/index.js';
import { back, pageParams, replace } from '../../lib/nav.js';
import { PageTooHeavy, pagePicture, showPage } from '../../lib/web-page.js';
import { BackLink } from '../../ui/BackLink.js';
import { Button } from '../../ui/Button.js';
import { Screen } from '../../ui/Screen.js';
import { TextField } from '../../ui/TextField.js';
import './App.css';

/** How many pictures the web view fetches at once. */
const PICTURES_AT_ONCE = 3;
/** How long the pictures are waited for in all: past it, the recipe is shown as it is. */
const PICTURES_TIME_MS = 30_000;

/**
 * Gives `recipe` the pictures of its page the api could not have
 * (`pictures_left`): a site that refuses it those answers the web view of
 * this device, the one the person was shown the page in when the site
 * refused that too. Each is fetched there and given to the recipe as a
 * picture of its own. One that is not had, or not taken, is left out: the
 * recipe is imported.
 */
async function bringPictures(recipe: ImportedRecipe): Promise<void> {
  const left = recipe.pictures_left ?? [];
  const until = Date.now() + PICTURES_TIME_MS;
  for (let from = 0; from < left.length && Date.now() < until; from += PICTURES_AT_ONCE) {
    const asked = left.slice(from, from + PICTURES_AT_ONCE);
    const had = await Promise.all(asked.map((one) => pagePicture(one.url)));
    // One at a time: each is a write of the same recipe.
    for (let i = 0; i < asked.length; i++) {
      const picture = had[i];
      if (!picture) continue;
      const file = { base64: picture.base64, mimeType: picture.mimeType || 'image/jpeg' };
      const step = asked[i]!.instruction;
      try {
        if (step === undefined) await setRecipeImage(recipe.id, file);
        else await setStepImage(recipe.id, step, file);
      } catch {
        // Not a picture the api takes: the recipe goes without.
      }
    }
  }
}

/**
 * Where a recipe is imported from a page of the web:
 * `recipe-import.lynx.bundle`. The address of the page is all that is
 * asked: the api fetches it and reads the recipe it holds. What it gives is
 * a recipe of the user, theirs to rewrite like one they wrote, and the
 * screen makes way for it. A page the api reads no recipe on is said as the
 * api words it.
 *
 * A site that refuses the api (`page_unreachable`) answers the person: the
 * screen then offers to open the page here, in a web view, where they pass
 * what the site asks. The page they are shown is sent to the api in place
 * of an address to fetch.
 *
 * Either way, the pictures of the page the api could not have are fetched
 * by the web view of this device (`bringPictures`): a site may give the api
 * its page and not its pictures.
 *
 * Opened with `url` (a page shared to the app from a browser), it imports
 * that page at once.
 */
export function App() {
  const shared = useRef(pageParams().url ?? '');
  const [busy, setBusy] = useState(false);
  const [failure, setFailure] = useState<unknown>(null);
  // The api could not read the page itself: the person may be able to.
  const [unreachable, setUnreachable] = useState(false);
  const url = useRef(shared.current);
  // Told apart from `busy`, which only changes with the next render: the
  // keyboard may confirm twice in a row.
  const sending = useRef(false);

  /** Makes way for the recipe `importing` gives; stays when it gives none. */
  const run = async (importing: () => Promise<Recipe | null>) => {
    if (sending.current) return;
    sending.current = true;
    setBusy(true);
    setFailure(null);
    try {
      const recipe = await importing();
      if (recipe) {
        await noteChange('recipes');
        // Imported for a dish: its form, under this screen, picks it.
        const forDish = pageParams().for ?? '';
        if (forDish !== '') {
          await handOver(forDish, summaryOf(recipe));
          back();
          return;
        }
        // The recipe takes the place of this screen; under it, the list.
        await replace('recipe', { id: recipe.id }).catch(back);
        return;
      }
    } catch (err) {
      setFailure(err);
    }
    sending.current = false;
    setBusy(false);
  };

  const submit = () =>
    run(async () => {
      setUnreachable(false);
      try {
        const recipe = await importRecipe(url.current);
        await bringPictures(recipe);
        return recipe;
      } catch (err) {
        if (err instanceof ApiError && err.code === PAGE_UNREACHABLE) setUnreachable(true);
        throw err;
      }
    });

  const openPage = () =>
    run(async () => {
      const page = await showPage(url.current.trim());
      // Left without taking it: the offer stands.
      if (page === null) return null;
      const recipe = await importRecipe(page.url, page.html);
      await bringPictures(recipe);
      return recipe;
    });

  useEffect(() => {
    if (shared.current) void submit();
  }, []);

  // The field says what is wrong with the address; anything else is said above.
  const refused = fieldMessage(failure, 'url');

  return (
    <Screen>
      <scroll-view className="page__scroll" scroll-orientation="vertical">
        <view className="content">
          <BackLink id="import-back" />
          <text className="h1">{t('import.title')}</text>
          <text className="muted">{t('import.text')}</text>
          {failure !== null && refused === undefined && (
            <text id="import-error" className="notice notice--error">
              {failure instanceof PageTooHeavy ? t('import.too_heavy') : errorMessage(failure)}
            </text>
          )}
          {unreachable && (
            <view id="import-offer" className="card import-offer">
              <text className="muted">{t('import.open.text')}</text>
              <Button
                id="import-open"
                label={t('import.open')}
                onTap={() => void openPage()}
                disabled={busy}
              />
            </view>
          )}
          <TextField
            id="import-url"
            label={t('import.url')}
            value={shared.current}
            onChange={(value) => (url.current = value)}
            type="url"
            placeholder="https://"
            maxlength={2000}
            confirmType="go"
            onConfirm={() => void submit()}
            error={refused}
          />
          <Button
            id="import-submit"
            label={t(busy ? 'import.importing' : 'import.submit')}
            onTap={() => void submit()}
            disabled={busy}
            kind={unreachable ? 'quiet' : 'primary'}
          />
        </view>
      </scroll-view>
    </Screen>
  );
}
