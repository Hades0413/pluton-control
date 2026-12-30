// @vitest-environment jsdom
import { render, screen } from '@testing-library/react';
import { fireEvent } from '@testing-library/react';
import { useState } from 'react';
import { describe, expect, it } from 'vitest';
import { useKeepFocus } from './keepFocus';

const NAMES = { row: 'row', step: 'step', title: 'title' };

/** Una fila que cambia de lista y un panel cuyo contenido se vuelve a dibujar. */
function Screen({ moved }: { moved: boolean }) {
  useKeepFocus();
  const [open] = useState(true);
  const row = (
    <button type="button" data-row="run:1">
      {NAMES.row}
    </button>
  );
  return (
    <>
      <h1 tabIndex={-1}>{NAMES.title}</h1>
      {moved ? <ul>{row}</ul> : <div>{row}</div>}
      {open && (
        <div data-panel="" tabIndex={-1}>
          <button key={String(moved)} type="button">
            {NAMES.step}
          </button>
        </div>
      )}
    </>
  );
}

const settle = () => new Promise((resolve) => setTimeout(resolve));

describe('the focus', () => {
  it.each(['row', 'step'])('stays on the %s although it is drawn again', async (name) => {
    const view = render(<Screen moved={false} />);
    const before = screen.getByRole('button', { name });
    before.focus();

    view.rerender(<Screen moved />);
    await settle();

    const after = screen.getByRole('button', { name });
    expect(after).not.toBe(before);
    expect(document.activeElement).toBe(after);
    view.unmount();
  });

  it('is not given back when the pointer let it go', async () => {
    const view = render(<Screen moved={false} />);
    const row = screen.getByRole('button', { name: 'row' });
    row.focus();
    fireEvent.pointerDown(document.body);
    row.blur();

    view.rerender(<Screen moved />);
    await settle();

    expect(document.activeElement).toBe(document.body);
    view.unmount();
  });
});
