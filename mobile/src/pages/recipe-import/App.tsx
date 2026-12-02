import { useEffect, useRef, useState } from '@lynx-js/react';

import { ApiError, errorMessage, fieldMessage } from '../../lib/api/client.js';
import { PAGE_UNREACHABLE, type Recipe, importRecipe, summaryOf } from '../../lib/api/recipes.js';
import { noteChange } from '../../lib/changes.js';
import { handOver } from '../../lib/lacking.js';
import { t } from '../../lib/i18n/index.js';
import { back, pageParams, replace } from '../../lib/nav.js';
import { PageTooHeavy, showPage } from '../../lib/web-page.js';
import { BackLink } from '../../ui/BackLink.js';
import { Button } from '../../ui/Button.js';
import { Screen } from '../../ui/Screen.js';
import { TextField } from '../../ui/TextField.js';
import './App.css';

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
        return await importRecipe(url.current);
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
      return importRecipe(page.url, page.html);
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
