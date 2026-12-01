import { render, waitFor } from '@lynx-js/react/testing-library';
import { afterEach, describe, expect, it, vi } from 'vitest';

import { find } from '../../test/screen.js';
import { OtherTimer, Timer } from './Timer.js';

let drawn = 0;

/** A screen around its timers, which counts how many times it is drawn. */
function Screen() {
  drawn++;
  return (
    <view>
      <Timer rings={1_600_000} onDrop={() => {}} />
      <OtherTimer step={2} rings={1_030_000} onGo={() => {}} />
    </view>
  );
}

afterEach(() => {
  vi.useRealTimers();
});

describe('the timers of the cooking screen', () => {
  it('count what is left themselves: the screen around them is not drawn again', async () => {
    vi.useFakeTimers({ toFake: ['Date'], now: 1_000_000 });
    drawn = 0;
    render(<Screen />);
    expect(find('cook-timer-clock')!.textContent).toBe('10:00');
    expect(find('cook-timer-2')!.textContent).toBe('Step 3 · 00:30');

    vi.setSystemTime(1_020_000);
    await waitFor(() => expect(find('cook-timer-clock')!.textContent).toBe('09:40'));
    await waitFor(() => expect(find('cook-timer-2')!.textContent).toBe('Step 3 · 00:10'));

    // Each says it rang at its own time.
    vi.setSystemTime(1_031_000);
    await waitFor(() => expect(find('cook-timer-2')!.textContent).toBe('Step 3 · Time is up'));
    await waitFor(() => expect(find('cook-timer-clock')!.textContent).toBe('09:29'));
    expect(drawn).toBe(1);
  });
});
