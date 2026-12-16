import { beforeEach, describe, expect, it, vi } from 'vitest';

const { store } = vi.hoisted(() => ({ store: new Map<string, string>() }));
vi.mock('sparkling-storage', () => ({
  getItem: (asked: { key: string }, answer: (res: unknown) => void) =>
    answer({ code: 1, data: { data: store.get(asked.key) } }),
  setItem: (asked: { key: string; data: string }, answer: (res: unknown) => void) => {
    store.set(asked.key, asked.data);
    answer({ code: 1 });
  },
}));

import { forgetReads, keepRead, keptRead } from './reads.js';

beforeEach(() => store.clear());

describe('what was read', () => {
  it('is kept by resource, in place of what was kept of it', async () => {
    expect(await keptRead('list')).toBeNull();
    await keepRead('list', { entries: [] });
    await keepRead('plat.p1', { id: 'p1', name: 'Supper' });
    await keepRead('plat.p1', { id: 'p1', name: 'Dinner' });
    expect(await keptRead('list')).toEqual({ entries: [] });
    expect(await keptRead('plat.p1')).toEqual({ id: 'p1', name: 'Dinner' });
  });

  it('lets go of the dishes read longest ago', async () => {
    await keepRead('plats', { plats: [] });
    for (let n = 0; n <= 40; n++) await keepRead(`plat.p${n}`, { id: `p${n}` });
    expect(await keptRead('plat.p0')).toBeNull();
    expect(await keptRead('plat.p1')).not.toBeNull();
    expect(await keptRead('plat.p40')).not.toBeNull();
    // What there is one of stays.
    expect(await keptRead('plats')).not.toBeNull();
  });

  it('is forgotten as a whole', async () => {
    await keepRead('settings', { list: {} });
    await keepRead('plat.p1', { id: 'p1' });
    await forgetReads();
    expect(await keptRead('settings')).toBeNull();
    expect(await keptRead('plat.p1')).toBeNull();
  });
});
