// @vitest-environment jsdom
import { act, cleanup, render } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vitest';
import { fakeData } from '../test/fixtures';
import { createFakeTransport } from '../transport/fake';
import { TransportContext } from '../transport/transport';
import { restoredSession, takeScreen, useRelease } from './release';
import { CHAT_HELD, SessionContext, SessionStore } from './session';

afterEach(() => {
  cleanup();
  delete window.__PLUTON_SCREEN__;
  window.location.hash = '';
});

function Asked() {
  useRelease();
  return null;
}

function ask(session: SessionStore, content: React.ReactNode = null) {
  const transport = createFakeTransport(fakeData());
  render(
    <TransportContext value={transport}>
      <SessionContext value={session}>
        <Asked />
        {content}
      </SessionContext>
    </TransportContext>,
  );
  act(() => transport.emitReleaseAsked());
  return transport.released;
}

describe('releasing the hidden window', () => {
  it('comes back to the same screen, filters and detail', () => {
    const session = new SessionStore();
    session.set('page.repos', 2);
    session.set('detail.repos', '10');
    window.location.hash = '#/repos';
    const [state] = ask(session);

    window.location.hash = '';
    window.__PLUTON_SCREEN__ = state!;
    const back = restoredSession(takeScreen());

    expect(back.entries()).toEqual({ 'page.repos': 2, 'detail.repos': '10' });
    expect(window.location.hash).toBe('#/repos');
    expect(takeScreen()).toBeNull();
  });

  it('opens the item of a notice instead', () => {
    window.__PLUTON_SCREEN__ = JSON.stringify({
      hash: '#/repos',
      values: { 'today.filters': { search: 'zzz' }, 'detail.repos': '10' },
      open: 'alert:10:1',
    });
    const back = restoredSession(takeScreen());

    expect(back.get('detail.today')).toBe('alert:10:1');
    expect(back.has('today.filters')).toBe(false);
    expect(window.location.hash).toBe('#/today');
  });

  it('starts afresh when what was kept cannot be read', () => {
    for (const bad of ['', '[]', '{', '"x"']) {
      window.__PLUTON_SCREEN__ = bad;
      expect(restoredSession(takeScreen()).entries()).toEqual({});
    }
  });

  it('stays while something would be lost', () => {
    expect(ask(new SessionStore(), <dialog open />)).toEqual([]);
    cleanup();
    expect(ask(new SessionStore(), <textarea defaultValue="a medias" />)).toEqual([]);
    cleanup();
    const downloading = new SessionStore();
    downloading.set('update.progress', 40);
    expect(ask(downloading)).toEqual([]);
    cleanup();
    const talking = new SessionStore();
    talking.set(CHAT_HELD, true);
    expect(ask(talking)).toEqual([]);
  });
});
