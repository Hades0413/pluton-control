// @vitest-environment jsdom
import { act, cleanup, render } from '@testing-library/react';
import { Profiler } from 'react';
import { I18nextProvider } from 'react-i18next';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { i18n } from '../i18n';
import es from '../locales/es.json';
import { Age } from './Age';

i18n.addResourceBundle('es', 'translation', es);

const NOW = new Date(2026, 11, 29, 12, 0).getTime();
const HOUR = 3600;
const DAY = 24 * HOUR;
const seconds = NOW / 1000;

let hidden = false;
const hide = (value: boolean) => {
  hidden = value;
  act(() => void document.dispatchEvent(new Event('visibilitychange')));
};

beforeEach(() => {
  hidden = false;
  vi.spyOn(document, 'hidden', 'get').mockImplementation(() => hidden);
  vi.useFakeTimers({ now: NOW });
});
afterEach(() => {
  cleanup();
  vi.useRealTimers();
  vi.restoreAllMocks();
});

function mount(ui: React.ReactNode) {
  const renders = vi.fn();
  const view = render(
    <I18nextProvider i18n={i18n}>
      <Profiler id="age" onRender={renders}>
        {ui}
      </Profiler>
    </I18nextProvider>,
  );
  return { ...view, renders, text: () => view.container.textContent };
}

describe('Age', () => {
  it('is relative under a day, and dated from then on', () => {
    expect(mount(<Age at={seconds - 180} />).text()).toBe('hace 3 minutos');
    cleanup();
    expect(mount(<Age at={seconds - 3 * DAY} />).text()).toBe('26 dic, hace 3 días');
    cleanup();
    expect(mount(<Age at={seconds - DAY} />).text()).toBe('28 dic, hace 1 día');
    cleanup();
    expect(mount(<Age at={seconds - 400 * DAY} />).text()).toBe('24 nov 2025, hace 1 año');
    cleanup();
    expect(mount(<Age at={seconds - 40 * DAY} />).text()).toBe('19 nov, hace 1 mes');
  });

  it('has a full and a relative form', () => {
    expect(mount(<Age at={seconds - 3 * DAY} variant="full" />).text()).toBe(
      '26 dic 2026, 12:00 (hace 3 días)',
    );
    cleanup();
    expect(mount(<Age at={seconds - 3 * DAY} variant="relative" />).text()).toBe('hace 3 días');
  });

  it('does not redraw while its text stays the same', () => {
    const view = mount(<Age at={seconds - 3 * HOUR} />);
    view.renders.mockClear();

    act(() => {
      vi.advanceTimersByTime(10 * 60_000);
    });

    expect(view.renders).not.toHaveBeenCalled();
    act(() => {
      vi.advanceTimersByTime(60 * 60_000);
    });
    expect(view.text()).toBe('hace 4 horas');
    expect(view.renders).toHaveBeenCalledTimes(1);
  });

  it('stops the timer while hidden and catches up when shown again', () => {
    const view = mount(
      <>
        <Age at={seconds - 60} />
        <Age at={seconds - 120} />
      </>,
    );
    expect(vi.getTimerCount()).toBe(1);

    hide(true);
    expect(vi.getTimerCount()).toBe(0);
    vi.setSystemTime(NOW + HOUR * 1000);
    hide(false);

    expect(view.text()).toBe('hace 1 horahace 1 hora');
    expect(vi.getTimerCount()).toBe(1);
    view.unmount();
    expect(vi.getTimerCount()).toBe(0);
  });
});
