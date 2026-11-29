import { render } from '@lynx-js/react/testing-library';
import { afterEach, describe, expect, it } from 'vitest';

import { find } from '../../test/screen.js';
import { App } from './App.js';

function opened(params: Record<string, string>, theme = 'light') {
  lynx.__globalProps = { theme, pageQuery: params };
}

afterEach(() => {
  lynx.__globalProps = {};
});

const SECTIONS = [
  'colors',
  'type',
  'shapes',
  'buttons',
  'fields',
  'cards',
  'steps',
  'loading',
  'empty',
  'bars',
];

describe('the gallery', () => {
  it('lists its sections', () => {
    opened({});
    render(<App />);
    for (const section of SECTIONS) {
      expect(find(`gallery-${section}`)).not.toBeNull();
    }
  });

  it.each(SECTIONS)('shows %s alone, in light and in dark', (section) => {
    for (const theme of ['light', 'dark']) {
      opened({ section }, theme);
      const { unmount } = render(<App />);
      expect(find(`gallery-section-${section}`)).not.toBeNull();
      expect(elementTree.root!.querySelector('.theme--dark') !== null).toBe(theme === 'dark');
      unmount();
    }
  });

  it('shows every base component', () => {
    const shown: Record<string, string[]> = {
      buttons: ['gallery-button-primary', 'gallery-button-quiet', 'gallery-button-danger'],
      fields: ['gallery-field', 'gallery-field-invalid'],
      cards: ['recipe-gallery-recipe', 'dish-gallery-dish'],
      steps: ['gallery-uses', 'gallery-uses-large', 'gallery-meter', 'gallery-marks'],
      loading: ['gallery-loading-cards', 'gallery-loading-rows', 'gallery-loading-page'],
      empty: ['gallery-empty', 'gallery-empty-action', 'gallery-empty-plain'],
      bars: ['offline', 'tab-recipes'],
    };
    for (const [section, ids] of Object.entries(shown)) {
      opened({ section });
      const { unmount } = render(<App />);
      for (const id of ids) expect(find(id), id).not.toBeNull();
      unmount();
    }
  });
});
