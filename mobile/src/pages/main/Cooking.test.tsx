import { render, waitFor } from '@lynx-js/react/testing-library';
import { beforeEach, describe, expect, it, vi } from 'vitest';

const { open, kept } = vi.hoisted(() => ({ open: vi.fn(), kept: new Map<string, string>() }));
vi.mock('sparkling-navigation', () => ({ open, close: vi.fn() }));
vi.mock('sparkling-storage', () => ({
  getItem: (asked: { key: string }, answer: (res: unknown) => void) =>
    answer({ code: 1, data: { data: kept.get(asked.key) } }),
  setItem: (asked: { key: string; data: string }, answer: (res: unknown) => void) => {
    kept.set(asked.key, asked.data);
    answer({ code: 1 });
  },
}));

import { endCooking, saveCooking } from '../../lib/cooking.js';
import { comeBack, find, tap } from '../../test/screen.js';
import { Cooking as Card, useCooked } from './Cooking.js';

/** The card, with what the shell reads for it. */
function Cooking() {
  return <Card cooked={useCooked()} />;
}

beforeEach(() => {
  open.mockReset();
  kept.clear();
  lynx.__globalProps = { language: 'en-US', theme: 'light' };
});

describe('being cooked', () => {
  it('shows nothing when nothing is being cooked', async () => {
    render(<Cooking />);
    await new Promise((resolve) => setTimeout(resolve, 10));
    expect(find('cooking')).toBeNull();
  });

  it('leads back to a recipe being cooked, on the step it was left at', async () => {
    await saveCooking('r1', { step: 1, timers: {}, title: 'Soup', steps: 3 });
    render(<Cooking />);
    await waitFor(() => expect(find('cooking-r1')).not.toBeNull());
    const said = [...find('cooking-r1')!.querySelectorAll('text')].map((el) => el.textContent);
    expect(said).toEqual(['Soup', 'Step 2 of 3', '›']);
    tap('cooking-r1');
    const scheme = open.mock.calls[0]![0].scheme as string;
    expect(scheme).toContain('bundle=cook.lynx.bundle');
    expect(scheme).toContain('id=r1');
  });

  it('follows what the cooking screen did once it is back in front', async () => {
    await saveCooking('r1', { step: 1, timers: {}, title: 'Soup', steps: 3 });
    render(<Cooking />);
    await waitFor(() => expect(find('cooking-r1')).not.toBeNull());
    await endCooking('r1');
    comeBack();
    await waitFor(() => expect(find('cooking')).toBeNull());
  });
});
