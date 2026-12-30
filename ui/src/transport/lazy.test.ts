import { describe, expect, it, vi } from 'vitest';
import { fakeData } from '../test/fixtures';
import { createFakeTransport } from './fake';
import { lazyTransport } from './lazy';

describe('lazy transport', () => {
  it('loads once, on the first call, and passes arguments and answers through', async () => {
    const fake = createFakeTransport(fakeData());
    const load = vi.fn(() => Promise.resolve(fake));
    const transport = lazyTransport(load);
    expect(load).not.toHaveBeenCalled();

    await expect(transport.appInfo()).resolves.toEqual(fake.data.appInfo);
    await transport.postpone([], 'day');

    expect(load).toHaveBeenCalledTimes(1);
    expect(fake.calls).toContain('postpone');
  });

  it('subscribes once loaded and unsubscribes, even before loading', async () => {
    const fake = createFakeTransport(fakeData());
    const transport = lazyTransport(() => Promise.resolve(fake));
    const listener = vi.fn();
    const dropped = vi.fn();

    transport.onDataChanged(dropped)();
    const stop = transport.onDataChanged(listener);
    await transport.appInfo();
    fake.emitDataChanged();
    stop();
    fake.emitDataChanged();

    expect(listener).toHaveBeenCalledTimes(1);
    expect(dropped).not.toHaveBeenCalled();
  });

  it('lets go of every subscription at once, without a promise in between', () => {
    const fake = createFakeTransport(fakeData());
    const transport = lazyTransport(() => Promise.resolve(fake));
    const names = Object.keys(fake).filter((name) => /^on[A-Z]/.test(name));

    expect(names).toContain('onReleaseAsked');
    for (const name of names) {
      const start = Reflect.get(transport, name) as (listener: () => void) => unknown;
      expect(
        start(() => undefined),
        name,
      ).toBeTypeOf('function');
    }
  });
});
