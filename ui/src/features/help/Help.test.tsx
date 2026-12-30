// @vitest-environment jsdom
import { cleanup, fireEvent, screen, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vitest';
import { renderApp } from '../../test/render';

afterEach(() => {
  cleanup();
  window.location.hash = '';
});

describe('explanations', () => {
  it('open and close with a button, not only on hover', async () => {
    renderApp(undefined, '#/ci');
    const ask = await screen.findByRole('button', { name: /¿Qué es un runner\?/ });
    expect(ask.getAttribute('aria-expanded')).toBe('false');

    fireEvent.click(ask);

    expect(ask.getAttribute('aria-expanded')).toBe('true');
    expect(screen.getByText(/El runner es el equipo/)).toBeDefined();
  });

  it('lead to the words of the guide, whatever was searched there', async () => {
    renderApp(undefined, '#/guide');
    fireEvent.change(await screen.findByRole('searchbox'), { target: { value: 'discos' } });
    expect(screen.queryByRole('heading', { name: 'Palabras' })).toBeNull();
    window.location.hash = '#/ci';
    fireEvent.click(await screen.findByRole('button', { name: /¿Qué es un runner\?/ }));

    fireEvent.click(screen.getByRole('button', { name: 'Más en la guía' }));

    expect(window.location.hash).toBe('#/guide');
    expect(await screen.findByRole('heading', { name: 'Palabras' })).toBeDefined();
  });

  it('can be hidden from Settings', async () => {
    renderApp(undefined, '#/settings');
    fireEvent.click(await screen.findByRole('checkbox', { name: 'Mostrar explicaciones' }));

    await waitFor(() => expect(screen.queryByRole('button', { name: /¿Qué es/ })).toBeNull());
  });
});
