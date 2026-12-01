import { render } from '@lynx-js/react/testing-library';
import { afterEach, describe, expect, it, vi } from 'vitest';

import { useFront, useShown } from './lifecycle.js';

const shown = vi.fn();
const front = vi.fn();

function Screen({ active }: { active: boolean }) {
  useShown(shown);
  useFront(active, front);
  return <view />;
}

function emit(...events: string[]) {
  const emitter = lynx.getJSModule('GlobalEventEmitter');
  events.forEach((event) => emitter.emit(event, []));
}

afterEach(() => {
  vi.useRealTimers();
  shown.mockReset();
  front.mockReset();
});

describe('back in front', () => {
  it('is said once per return, whatever events tell of it', () => {
    vi.useFakeTimers({ toFake: ['Date'], now: 1_000_000 });
    render(<Screen active={true} />);
    emit('onEnterForeground', 'onShow', 'viewAppeared');
    vi.setSystemTime(1_000_300);
    emit('viewAppeared');
    expect(shown).toHaveBeenCalledTimes(1);

    // Another return, later.
    vi.setSystemTime(1_005_000);
    emit('viewAppeared', 'onShow');
    expect(shown).toHaveBeenCalledTimes(2);
  });

  it('is said to every screen that listens, and no longer once it is gone', () => {
    vi.useFakeTimers({ toFake: ['Date'], now: 2_000_000 });
    const other = vi.fn();
    function Other() {
      useShown(other);
      return <view />;
    }
    const { unmount } = render(
      <view>
        <Screen active={true} />
        <Other />
      </view>
    );
    emit('onShow');
    expect([shown.mock.calls.length, other.mock.calls.length]).toEqual([1, 1]);
    unmount();
    vi.setSystemTime(2_010_000);
    emit('onShow');
    expect(shown).toHaveBeenCalledTimes(1);
  });

  it('brings in front what is shown: selected again, or there when the container returns', () => {
    vi.useFakeTimers({ toFake: ['Date'], now: 3_000_000 });
    const { rerender } = render(<Screen active={true} />);
    // Just read: being shown first is not coming back.
    expect(front).not.toHaveBeenCalled();
    emit('onShow');
    expect(front).toHaveBeenCalledTimes(1);

    rerender(<Screen active={false} />);
    vi.setSystemTime(3_010_000);
    emit('onShow');
    expect(front).toHaveBeenCalledTimes(1);

    rerender(<Screen active={true} />);
    expect(front).toHaveBeenCalledTimes(2);
  });
});
