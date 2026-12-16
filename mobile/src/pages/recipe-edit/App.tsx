import { useEffect, useRef, useState } from '@lynx-js/react';

import { ApiError, errorMessage, fieldMessage } from '../../lib/api/client.js';
import {
  type Recipe,
  type RecipeSummary,
  createRecipe,
  editRecipe,
  getRecipe,
  imageUrl,
  removeRecipeImage,
  setRecipeImage,
  setStepImage,
  summaryOf,
} from '../../lib/api/recipes.js';
import { noteChange } from '../../lib/changes.js';
import { handOver } from '../../lib/lacking.js';
import { t } from '../../lib/i18n/index.js';
import { back, pageParams, replace } from '../../lib/nav.js';
import { type Picture, choosePicture, dataUrl } from '../../lib/picture.js';
import {
  type RecipeForm,
  type Sent,
  type StepRow,
  blankIngredient,
  blankStep,
  bodyOf,
  emptyForm,
  formOf,
} from '../../lib/recipe-form.js';
import { BackLink } from '../../ui/BackLink.js';
import { Button } from '../../ui/Button.js';
import { Screen } from '../../ui/Screen.js';
import { TextField } from '../../ui/TextField.js';
import './App.css';

/** The most rows of each kind a recipe holds, as the api bounds them. */
const MAX_ROWS = 100;

/** What the api refused of the thing at `path` of the body, or of a field of it. */
function refusedUnder(err: unknown, path: string): string | undefined {
  if (!(err instanceof ApiError)) return undefined;
  return err.fields.find((one) => one.field === path || one.field.startsWith(`${path}.`))?.message;
}

/**
 * The form a recipe is written with, `recipe-edit.lynx.bundle`: a new one
 * when it is opened without an `id`, the recipe `id` rewritten otherwise.
 * Imported or written, a recipe is rewritten the same way.
 *
 * Everything a recipe says is sent as a whole. An ingredient and a step are
 * a row each; the rows left blank are not part of the recipe. What the api
 * refuses of a field is said under the field, or under the row for the
 * fields of an ingredient and of a step.
 *
 * A picture is a command of its own, sent once the recipe is written: that
 * of the recipe, then that of each step, to the place the step then has.
 * When the api refuses one (too heavy), the recipe stays written without
 * it, and the form says both.
 */
export function App() {
  const opened = pageParams().id ?? '';
  // The form of a dish that lacks the recipe, when it was opened from one.
  const forDish = pageParams().for ?? '';
  // The recipe the form rewrites: the one it was opened for, or the one it
  // wrote when its picture was then refused.
  const id = useRef(opened);
  // The fields keep their own text; the form holds it as it is typed and
  // is only rendered again when a row comes or goes.
  const form = useRef<RecipeForm | undefined>(opened === '' ? emptyForm() : undefined);
  const [ready, setReady] = useState(opened === '');
  const [, setRows] = useState(0);
  const [busy, setBusy] = useState(false);
  // Told apart from `busy`, which only changes with the next render: a
  // recipe must not be written twice.
  const saving = useRef(false);
  const [failure, setFailure] = useState<unknown>(null);
  // What was sent last: which row each refused thing of the body is.
  const sent = useRef<Sent | undefined>(undefined);
  // The picture the recipe shows, the one chosen in its place, and whether
  // the one it shows is to be taken off.
  const [shown, setShown] = useState<Recipe['image']>(undefined);
  const [picture, setPicture] = useState<Picture | null>(null);
  const [removing, setRemoving] = useState(false);
  // The recipe was written, its picture refused.
  const [pictureFailure, setPictureFailure] = useState<unknown>(null);
  // The recipe this form wrote, as a list shows it.
  const written = useRef<RecipeSummary | null>(null);
  // The picker could not hand over what was chosen in it: for the recipe,
  // or for the step of a row, by its key.
  const [notChosen, setNotChosen] = useState(false);
  const [stepNotChosen, setStepNotChosen] = useState<number | null>(null);

  const load = () => {
    setFailure(null);
    getRecipe(opened).then(
      (recipe) => {
        form.current = formOf(recipe);
        setShown(recipe.image);
        setReady(true);
      },
      (err: unknown) => setFailure(err)
    );
  };

  useEffect(() => {
    if (opened !== '') load();
  }, []);

  const rendered = () => setRows((count) => count + 1);

  const choose = async () => {
    if (busy) return;
    setNotChosen(false);
    try {
      const chosen = await choosePicture();
      if (chosen) {
        setPicture(chosen);
        setRemoving(false);
        setPictureFailure(null);
      }
    } catch (err) {
      console.error(err);
      setNotChosen(true);
    }
  };

  const unchoose = () => {
    if (busy) return;
    setPictureFailure(null);
    setNotChosen(false);
    if (picture) setPicture(null);
    else setRemoving(true);
  };

  const chooseFor = async (row: StepRow) => {
    if (busy) return;
    setStepNotChosen(null);
    try {
      const chosen = await choosePicture();
      if (chosen) {
        row.picture = chosen;
        setPictureFailure(null);
        rendered();
      }
    } catch (err) {
      console.error(err);
      setStepNotChosen(row.key);
    }
  };

  /** Back to the picture the step shows, or without that one. */
  const unchooseFor = (row: StepRow) => {
    if (busy) return;
    setPictureFailure(null);
    setStepNotChosen(null);
    if (row.picture) row.picture = null;
    else {
      row.imageId = '';
      row.image = undefined;
    }
    rendered();
  };

  /**
   * Gives the steps that were sent the pictures chosen for them, each at
   * the place it has in the recipe as written. What the api refused of the
   * first one it refused, when it did.
   */
  const sendStepPictures = async (rows: StepRow[], keys: number[]): Promise<unknown> => {
    let refused: unknown = null;
    let taken = false;
    for (let index = 0; index < keys.length; index += 1) {
      const row = rows.find((one) => one.key === keys[index]);
      if (!row?.picture) continue;
      try {
        await setStepImage(id.current, index, row.picture);
        row.picture = null;
        taken = true;
      } catch (err) {
        refused = refused ?? err;
      }
    }
    if (refused === null || !taken) return refused;
    // The form stays: its rows keep the pictures the api took by what the
    // recipe now knows them by.
    try {
      const steps = (await getRecipe(id.current)).instructions;
      for (let index = 0; index < keys.length; index += 1) {
        const row = rows.find((one) => one.key === keys[index]);
        const step = steps[index];
        if (!row || !step) continue;
        row.imageId = step.image_id ?? '';
        row.image = step.image;
      }
    } catch (err) {
      console.error(err);
    }
    return refused;
  };

  /** Leaves the form for the recipe it wrote. */
  const leave = async (recipeId: string) => {
    await noteChange('recipes');
    // Written for a dish: its form, under this screen, picks it.
    if (forDish !== '' && written.current) {
      await handOver(forDish, written.current);
      back();
      return;
    }
    // Opened from the recipe, which is under this screen: back to it. A
    // recipe just written takes the place of the form instead.
    if (opened !== '') back();
    else await replace('recipe', { id: recipeId }).catch(back);
  };

  const save = async () => {
    const typed = form.current;
    if (saving.current || !typed) return;
    saving.current = true;
    setBusy(true);
    setFailure(null);
    setPictureFailure(null);
    const sending = bodyOf(typed);
    sent.current = sending;
    try {
      if (id.current === '') {
        const recipe = await createRecipe(sending.body);
        id.current = recipe.id;
        written.current = summaryOf(recipe);
      } else {
        await editRecipe(id.current, sending.body);
        // Written a moment ago without its picture, and typed again since.
        if (written.current) written.current = { ...written.current, title: sending.body.title };
      }
    } catch (err) {
      setFailure(err);
      saving.current = false;
      setBusy(false);
      return;
    }
    let refused: unknown = null;
    try {
      if (picture) {
        await setRecipeImage(id.current, picture);
        setPicture(null);
      } else if (removing && shown) {
        await removeRecipeImage(id.current);
      }
    } catch (err) {
      refused = err;
    }
    const stepRefused = await sendStepPictures(typed.steps, sending.stepKeys);
    refused = refused ?? stepRefused;
    if (refused !== null) {
      // The recipe is written all the same: the list is to show it.
      await noteChange('recipes');
      setPictureFailure(refused);
      saving.current = false;
      setBusy(false);
      return;
    }
    await leave(id.current);
  };

  const ingredientRefusal = (key: number): string | undefined => {
    const index = sent.current?.ingredientKeys.indexOf(key) ?? -1;
    return index < 0 ? undefined : refusedUnder(failure, `ingredients[${index}]`);
  };

  const stepRefusal = (key: number): string | undefined => {
    const index = sent.current?.stepKeys.indexOf(key) ?? -1;
    return index < 0 ? undefined : refusedUnder(failure, `instructions[${index}]`);
  };

  const typed = form.current;
  const preview = picture ? dataUrl(picture) : shown && !removing ? imageUrl(shown.small) : null;

  return (
    <Screen>
      <scroll-view className="page__scroll" scroll-orientation="vertical">
        <view className="content">
          <BackLink id="edit-back" label={t('common.cancel')} />
          <text id="edit-title" className="h1">
            {t(opened === '' ? 'recipe.new.title' : 'recipe.edit.title')}
          </text>
          {failure !== null && (
            <text id="edit-error" className="notice notice--error">
              {errorMessage(failure)}
            </text>
          )}
          {!ready && failure !== null && (
            <Button id="edit-retry" kind="quiet" label={t('common.retry')} onTap={load} />
          )}
          {ready && typed && (
            <>
              <TextField
                id="edit-recipe-title"
                label={t('recipe.title')}
                value={typed.title}
                onChange={(value) => (typed.title = value)}
                maxlength={200}
                confirmType="next"
                error={fieldMessage(failure, 'title')}
              />
              <TextField
                id="edit-description"
                label={t('recipe.description')}
                value={typed.description}
                onChange={(value) => (typed.description = value)}
                maxlength={2000}
                multiline={true}
                error={fieldMessage(failure, 'description')}
              />
              <view className="edit__numbers">
                <view className="edit__number">
                  <TextField
                    id="edit-prep"
                    label={t('recipe.prep_minutes')}
                    value={typed.prepMinutes}
                    onChange={(value) => (typed.prepMinutes = value)}
                    type="number"
                    maxlength={5}
                    confirmType="next"
                    error={fieldMessage(failure, 'prep_minutes')}
                  />
                </view>
                <view className="edit__number">
                  <TextField
                    id="edit-cook"
                    label={t('recipe.cook_minutes')}
                    value={typed.cookMinutes}
                    onChange={(value) => (typed.cookMinutes = value)}
                    type="number"
                    maxlength={5}
                    confirmType="next"
                    error={fieldMessage(failure, 'cook_minutes')}
                  />
                </view>
                <view className="edit__number">
                  <TextField
                    id="edit-servings"
                    label={t('recipe.servings')}
                    value={typed.servings}
                    onChange={(value) => (typed.servings = value)}
                    type="number"
                    maxlength={4}
                    confirmType="next"
                    error={fieldMessage(failure, 'servings')}
                  />
                </view>
              </view>

              <text className="h2">{t('recipe.ingredients')}</text>
              <text className="muted">{t('recipe.ingredients.hint')}</text>
              {fieldMessage(failure, 'ingredients') !== undefined && (
                <text className="field__error">{fieldMessage(failure, 'ingredients')}</text>
              )}
              {typed.ingredients.map((row, index) => {
                const refused = ingredientRefusal(row.key);
                return (
                  <view key={row.key} className="edit__row">
                    <view className="edit__cells">
                      <view className="edit__quantity">
                        <TextField
                          id={`edit-ingredient-${index}-quantity`}
                          label={t('recipe.ingredient.quantity')}
                          placeholder={t('recipe.ingredient.quantity')}
                          bare={true}
                          value={row.quantity}
                          onChange={(value) => (row.quantity = value)}
                          type="digit"
                          maxlength={12}
                          confirmType="next"
                        />
                      </view>
                      <view className="edit__unit">
                        <TextField
                          id={`edit-ingredient-${index}-unit`}
                          label={t('recipe.ingredient.unit')}
                          placeholder={t('recipe.ingredient.unit')}
                          bare={true}
                          value={row.unit}
                          onChange={(value) => (row.unit = value)}
                          maxlength={32}
                          confirmType="next"
                        />
                      </view>
                      <view className="edit__name">
                        <TextField
                          id={`edit-ingredient-${index}-name`}
                          label={t('recipe.ingredient.name')}
                          placeholder={t('recipe.ingredient.name')}
                          bare={true}
                          value={row.name}
                          onChange={(value) => (row.name = value)}
                          maxlength={200}
                          confirmType="next"
                        />
                      </view>
                      <text
                        id={`edit-ingredient-${index}-remove`}
                        className="edit__remove"
                        accessibility-element={true}
                        accessibility-label={t('recipe.row.remove')}
                        accessibility-traits="button"
                        bindtap={() => {
                          typed.ingredients = typed.ingredients.filter((one) => one !== row);
                          rendered();
                        }}
                      >
                        ×
                      </text>
                    </view>
                    <TextField
                      id={`edit-ingredient-${index}-note`}
                      label={t('recipe.ingredient.note')}
                      placeholder={t('recipe.ingredient.note')}
                      bare={true}
                      value={row.note}
                      onChange={(value) => (row.note = value)}
                      maxlength={200}
                      confirmType="next"
                    />
                    {refused !== undefined && <text className="field__error">{refused}</text>}
                  </view>
                );
              })}
              {typed.ingredients.length < MAX_ROWS && (
                <text
                  id="edit-ingredient-add"
                  className="link"
                  accessibility-element={true}
                  accessibility-traits="button"
                  bindtap={() => {
                    typed.ingredients = [...typed.ingredients, blankIngredient()];
                    rendered();
                  }}
                >
                  {t('recipe.ingredient.add')}
                </text>
              )}

              <text className="h2">{t('recipe.instructions')}</text>
              <text className="muted">{t('recipe.instructions.hint')}</text>
              {fieldMessage(failure, 'instructions') !== undefined && (
                <text className="field__error">{fieldMessage(failure, 'instructions')}</text>
              )}
              {typed.steps.map((row, index) => {
                const refused = stepRefusal(row.key);
                const stepPreview = row.picture
                  ? dataUrl(row.picture)
                  : row.image
                    ? imageUrl(row.image.small)
                    : null;
                return (
                  <view key={row.key} className="edit__row">
                    <view className="edit__step-head">
                      <text className="field__label">
                        {t('recipe.instruction', { number: index + 1 })}
                      </text>
                      <text
                        id={`edit-step-${index}-remove`}
                        className="edit__remove"
                        accessibility-element={true}
                        accessibility-label={t('recipe.row.remove')}
                        accessibility-traits="button"
                        bindtap={() => {
                          typed.steps = typed.steps.filter((one) => one !== row);
                          rendered();
                        }}
                      >
                        ×
                      </text>
                    </view>
                    <TextField
                      id={`edit-step-${index}-text`}
                      label={t('recipe.instruction', { number: index + 1 })}
                      bare={true}
                      value={row.text}
                      onChange={(value) => (row.text = value)}
                      maxlength={4000}
                      multiline={true}
                    />
                    <view className="edit__timer">
                      <TextField
                        id={`edit-step-${index}-timer`}
                        label={t('recipe.instruction.timer')}
                        placeholder={t('recipe.instruction.timer')}
                        bare={true}
                        value={row.timerMinutes}
                        onChange={(value) => (row.timerMinutes = value)}
                        type="number"
                        maxlength={5}
                        confirmType="next"
                      />
                    </view>
                    {stepPreview !== null && (
                      <image
                        id={`edit-step-${index}-picture`}
                        className="edit__picture"
                        src={stepPreview}
                        mode="aspectFill"
                      />
                    )}
                    <view className="edit__picture-actions">
                      <text
                        id={`edit-step-${index}-picture-choose`}
                        className="link"
                        accessibility-element={true}
                        accessibility-traits="button"
                        bindtap={() => void chooseFor(row)}
                      >
                        {t(
                          stepPreview === null
                            ? 'recipe.instruction.picture.choose'
                            : 'recipe.picture.change'
                        )}
                      </text>
                      {stepPreview !== null && (
                        <text
                          id={`edit-step-${index}-picture-remove`}
                          className="link edit__picture-remove"
                          accessibility-element={true}
                          accessibility-traits="button"
                          bindtap={() => unchooseFor(row)}
                        >
                          {t('recipe.picture.remove')}
                        </text>
                      )}
                    </view>
                    {stepNotChosen === row.key && (
                      <text
                        id={`edit-step-${index}-picture-not-chosen`}
                        className="notice notice--error"
                      >
                        {t('recipe.picture.not_chosen')}
                      </text>
                    )}
                    {refused !== undefined && <text className="field__error">{refused}</text>}
                  </view>
                );
              })}
              {typed.steps.length < MAX_ROWS && (
                <text
                  id="edit-step-add"
                  className="link"
                  accessibility-element={true}
                  accessibility-traits="button"
                  bindtap={() => {
                    typed.steps = [...typed.steps, blankStep()];
                    rendered();
                  }}
                >
                  {t('recipe.instruction.add')}
                </text>
              )}

              <text className="h2">{t('recipe.picture')}</text>
              {preview !== null && (
                <image
                  id="edit-picture"
                  className="edit__picture"
                  src={preview}
                  mode="aspectFill"
                />
              )}
              <view className="edit__picture-actions">
                <text
                  id="edit-picture-choose"
                  className="link"
                  accessibility-element={true}
                  accessibility-traits="button"
                  bindtap={() => void choose()}
                >
                  {t(preview === null ? 'recipe.picture.choose' : 'recipe.picture.change')}
                </text>
                {preview !== null && (
                  <text
                    id="edit-picture-remove"
                    className="link edit__picture-remove"
                    accessibility-element={true}
                    accessibility-traits="button"
                    bindtap={unchoose}
                  >
                    {t('recipe.picture.remove')}
                  </text>
                )}
              </view>
              {notChosen && (
                <text id="edit-picture-not-chosen" className="notice notice--error">
                  {t('recipe.picture.not_chosen')}
                </text>
              )}
              {pictureFailure !== null && (
                <text id="edit-picture-error" className="notice notice--error">
                  {`${t('recipe.saved_without_picture')} ${errorMessage(pictureFailure)}`}
                </text>
              )}

              <Button
                id="edit-save"
                label={t(busy ? 'recipe.saving' : 'recipe.save')}
                onTap={() => void save()}
                disabled={busy}
              />
            </>
          )}
        </view>
      </scroll-view>
    </Screen>
  );
}
