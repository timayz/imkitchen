import { useRef, useState } from '@lynx-js/react';

import { errorMessage, fieldMessage } from '../../lib/api/client.js';
import { importRecipe } from '../../lib/api/recipes.js';
import { noteChange } from '../../lib/changes.js';
import { t } from '../../lib/i18n/index.js';
import { back, replace } from '../../lib/nav.js';
import { BackLink } from '../../ui/BackLink.js';
import { Button } from '../../ui/Button.js';
import { Screen } from '../../ui/Screen.js';
import { TextField } from '../../ui/TextField.js';

/**
 * Where a recipe is imported from a page of the web:
 * `recipe-import.lynx.bundle`. The address of the page is all that is
 * asked: the api fetches it and reads the recipe it holds. What it gives is
 * a recipe of the user, theirs to rewrite like one they wrote, and the
 * screen makes way for it. A page the api cannot read, or reads no recipe
 * on, is said as the api words it.
 */
export function App() {
  const [busy, setBusy] = useState(false);
  const [failure, setFailure] = useState<unknown>(null);
  const url = useRef('');
  // Told apart from `busy`, which only changes with the next render: the
  // keyboard may confirm twice in a row.
  const sending = useRef(false);

  const submit = async () => {
    if (sending.current) return;
    sending.current = true;
    setBusy(true);
    setFailure(null);
    try {
      const recipe = await importRecipe(url.current);
      await noteChange('recipes');
      // The recipe takes the place of this screen; under it, the list.
      await replace('recipe', { id: recipe.id }).catch(back);
    } catch (err) {
      setFailure(err);
      sending.current = false;
      setBusy(false);
    }
  };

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
              {errorMessage(failure)}
            </text>
          )}
          <TextField
            id="import-url"
            label={t('import.url')}
            value=""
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
          />
        </view>
      </scroll-view>
    </Screen>
  );
}
