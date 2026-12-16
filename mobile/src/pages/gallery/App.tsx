import type { ReactNode } from '@lynx-js/react';

import type { Plat } from '../../lib/api/plats.js';
import type { RecipeSummary } from '../../lib/api/recipes.js';
import { pageParams, push } from '../../lib/nav.js';
import { palette, theme } from '../../lib/theme.js';
import { BackLink } from '../../ui/BackLink.js';
import { BottomTabs } from '../../ui/BottomTabs.js';
import { Button } from '../../ui/Button.js';
import { DishCard } from '../../ui/DishCard.js';
import { EmptyState } from '../../ui/EmptyState.js';
import { Loading } from '../../ui/Loading.js';
import { Meter } from '../../ui/Meter.js';
import { OfflineBanner } from '../../ui/OfflineBanner.js';
import { RecipeCard } from '../../ui/RecipeCard.js';
import { Screen } from '../../ui/Screen.js';
import { TextField } from '../../ui/TextField.js';
import { Uses } from '../../ui/Uses.js';
import './App.css';

/**
 * Every component of the app and every token it is drawn with:
 * `gallery.lynx.bundle`, a screen for who builds the app, in a build that
 * has the development tools (`DEV_TOOLS` in src/lib/config.ts). Not
 * translated: no user reads it.
 *
 * Without a `section` it lists them; with one it shows that one alone, so
 * that each fits a screen (and a screenshot). It follows the theme of the
 * system as every screen does: switch the system to see the other one.
 */
export function App() {
  const asked = pageParams().section;
  const section = SECTIONS.find(({ key }) => key === asked);

  if (section === undefined) {
    return (
      <Screen>
        <scroll-view className="page__scroll" scroll-orientation="vertical">
          <view className="content">
            <BackLink id="gallery-back" />
            <text className="h1">Components</text>
            <text className="muted">{`The ${theme()} theme, as the system asks.`}</text>
            <view className="card">
              {SECTIONS.map(({ key, title }, index) => (
                <view
                  key={key}
                  id={`gallery-${key}`}
                  className={index === 0 ? 'row' : 'row row--divided'}
                  accessibility-element={true}
                  accessibility-label={title}
                  accessibility-traits="button"
                  bindtap={() => void push('gallery', { section: key })}
                >
                  <text className="body">{title}</text>
                  <text className="muted">›</text>
                </view>
              ))}
            </view>
          </view>
        </scroll-view>
      </Screen>
    );
  }

  return (
    <Screen>
      <scroll-view className="page__scroll" scroll-orientation="vertical">
        <view id={`gallery-section-${section.key}`} className="content">
          <BackLink id="gallery-back" label="Components" />
          <text className="h1">{section.title}</text>
          {section.render()}
        </view>
      </scroll-view>
    </Screen>
  );
}

const noop = () => {};

const RECIPE: RecipeSummary = {
  id: 'gallery-recipe',
  title: 'Tarte aux pommes & crème fraîche',
  prep_minutes: 25,
  cook_minutes: 35,
  servings: 6,
  created_at: 0,
  updated_at: 0,
};

/** What a step takes of the ingredients it names. */
const USED = [
  { name: 'flour', quantity: 200, unit: 'g' },
  { name: 'eggs', quantity: 2 },
  { name: 'salt' },
];

const PLAT: Plat = {
  id: 'gallery-dish',
  name: 'Sunday lunch',
  recipes: [RECIPE, { ...RECIPE, id: 'gallery-recipe-2', title: 'Green salad' }],
  created_at: 0,
  updated_at: 0,
};

const SIZES = ['5xl', '4xl', '3xl', '2xl', 'xl', 'lg', 'base', 'sm', 'xs'];
const SPACES = [1, 2, 3, 4, 5, 6, 8, 10, 12, 16];

const SECTIONS: { key: string; title: string; render: () => ReactNode }[] = [
  {
    key: 'colors',
    title: 'Colours',
    render: () => (
      <view className="gallery__swatches">
        {Object.entries(palette[theme()]).map(([name, value]) => (
          <view key={name} className="gallery__swatch">
            {/* The one place a colour is not taken through `var()`: each
                token is shown under its own name. */}
            <view className="gallery__chip" style={{ backgroundColor: value }} />
            <text className="small">{name}</text>
          </view>
        ))}
      </view>
    ),
  },
  {
    key: 'type',
    title: 'Typography',
    render: () => (
      <>
        <text className="h1">Title of a screen</text>
        <text className="h2">Title of a part</text>
        <text className="body">The text of a screen, as a recipe is read.</text>
        <text className="muted">What is said beside it, muted.</text>
        <text className="small">What is said in passing, small.</text>
        <text className="label">A label</text>
        <text className="link">A link</text>
        <text className="h2">Cut short</text>
        <text className="small" text-maxline="1">
          One line and no more: Green salad · Tarte aux pommes & crème fraîche · Blinis · Soup
        </text>
        <text className="body" text-maxline="2">
          Two lines and no more: peel the apples, slice them thin and lay them over the pastry, then
          bake until the edges are golden and the kitchen smells of butter.
        </text>
        <text className="h2">Scale</text>
        {SIZES.map((size) => (
          <view key={size}>
            <text className="small">{size}</text>
            <text className={`gallery__text gallery__text--title gallery__text--${size}`}>
              Tarte aux pommes
            </text>
            <text className={`gallery__text gallery__text--${size}`}>180 °C, 35 min</text>
          </view>
        ))}
      </>
    ),
  },
  {
    key: 'shapes',
    title: 'Spacing, radius, elevation',
    render: () => (
      <>
        <text className="h2">Spacing</text>
        {SPACES.map((step) => (
          <view key={step} className="row">
            <text className="small">{`space-${step}`}</text>
            <view className={`gallery__bar gallery__bar--${step}`} />
          </view>
        ))}
        <text className="h2">Radius</text>
        <view className="gallery__shapes">
          {['sm', 'md', 'lg', 'xl', 'full'].map((radius) => (
            <view key={radius} className={`gallery__shape gallery__shape--${radius}`} />
          ))}
        </view>
        <text className="h2">Elevation</text>
        <view className="gallery__shapes">
          {['sm', 'md', 'lg'].map((shadow) => (
            <view
              key={shadow}
              className={`gallery__shape gallery__lifted gallery__lifted--${shadow}`}
            />
          ))}
        </view>
      </>
    ),
  },
  {
    key: 'buttons',
    title: 'Buttons',
    render: () => (
      <>
        <Button id="gallery-button-primary" label="Start cooking" onTap={noop} />
        <Button id="gallery-button-sun" kind="sun" label="Cook" onTap={noop} />
        <Button id="gallery-button-quiet" kind="quiet" label="Edit the recipe" onTap={noop} />
        <Button id="gallery-button-danger" kind="danger" label="Delete the recipe" onTap={noop} />
        <Button id="gallery-button-disabled" label="Saving…" onTap={noop} disabled={true} />
        <Button
          id="gallery-button-quiet-disabled"
          kind="quiet"
          label="Cancel"
          onTap={noop}
          disabled={true}
        />
        <text className="link">A link</text>
      </>
    ),
  },
  {
    key: 'fields',
    title: 'Fields',
    render: () => (
      <>
        <TextField id="gallery-field" label="Title" value="Tarte aux pommes" onChange={noop} />
        <TextField
          id="gallery-field-empty"
          label="Source"
          value=""
          placeholder="https://"
          hint="Where the recipe comes from."
          onChange={noop}
        />
        <TextField
          id="gallery-field-invalid"
          label="Servings"
          type="number"
          value="0"
          error="A recipe serves at least one."
          onChange={noop}
        />
        <TextField
          id="gallery-field-area"
          label="Description"
          multiline={true}
          value="Thin slices, a little butter, no cinnamon."
          onChange={noop}
        />
        <TextField
          id="gallery-field-bare"
          label="Search"
          bare={true}
          placeholder="Search"
          value=""
          onChange={noop}
        />
      </>
    ),
  },
  {
    key: 'cards',
    title: 'Cards and notices',
    render: () => (
      <>
        <RecipeCard recipe={RECIPE} onTap={noop} />
        <DishCard plat={PLAT} onTap={noop} />
        <view className="card">
          <view className="row">
            <text className="body">Preparation</text>
            <text className="muted">25 min</text>
          </view>
          <view className="row row--divided">
            <text className="body">Cooking</text>
            <text className="muted">35 min</text>
          </view>
        </view>
        <text className="notice notice--done">The recipe is saved.</text>
        <text className="notice notice--error">The title is missing.</text>
        <view className="gallery__row">
          <text className="chip">Administrator</text>
          <text className="chip chip--quiet">Preparation 25 min</text>
          <text className="chip chip--sun">Cooking</text>
          <text className="chip chip--done">done</text>
          <text className="chip chip--warning">Then wait 5 min</text>
          <text className="chip chip--danger">Deleted</text>
        </view>
      </>
    ),
  },
  {
    key: 'steps',
    title: 'Steps and progress',
    render: () => (
      <>
        <text className="h2">What a step takes</text>
        <Uses id="gallery-uses" ingredients={USED} />
        <Uses id="gallery-uses-large" ingredients={USED} large={true} />
        <text className="h2">How far along</text>
        <Meter id="gallery-meter" value={2} max={5} />
        <Meter id="gallery-marks" value={2} max={5} marks={true} />
        <text className="h2">With a busy hand</text>
        <Button id="gallery-button-large" label="Next" onTap={noop} large={true} />
      </>
    ),
  },
  {
    key: 'loading',
    title: 'Loading',
    render: () => (
      <>
        <Loading id="gallery-loading-cards" kind="cards" />
        <Loading id="gallery-loading-rows" kind="rows" />
        <Loading id="gallery-loading-page" kind="page" />
      </>
    ),
  },
  {
    key: 'empty',
    title: 'Empty state',
    render: () => (
      <>
        <EmptyState
          id="gallery-empty"
          title="No recipe yet"
          text="Write your first one, or import it from the page it is on."
          action={{ label: 'New recipe', onTap: noop }}
        />
        <EmptyState id="gallery-empty-plain" text="No recipe is found." />
      </>
    ),
  },
  {
    key: 'bars',
    title: 'Bars',
    render: () => (
      <>
        <OfflineBanner onRetry={noop} />
        <BottomTabs
          tabs={[
            { key: 'list', label: 'Kitchen' },
            { key: 'dishes', label: 'Dishes' },
            { key: 'groceries', label: 'Groceries' },
            { key: 'settings', label: 'Settings' },
          ]}
          active="dishes"
          onSelect={noop}
        />
      </>
    ),
  },
];
