// @vitest-environment jsdom
/** La nota semanal con el transporte falso: carpeta, opciones, escritura y cada fallo. */
import { cleanup, fireEvent, screen, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vitest';
import es from '../../locales/es.json';
import { fakeData } from '../../test/fixtures';
import { renderApp } from '../../test/render';
import { featureErrorCodeSchema } from '../../transport/feature-schemas';
import { createFakeTransport, type FakeData } from '../../transport/fake';
import { isNoteFolder } from './NoteSection';

afterEach(() => {
  cleanup();
  window.location.hash = '';
});

const FOLDER = '/home/ejemplo/Notas';
const PATH = `${FOLDER}/Estado de mis repos 2026-W53.md`;

async function section(change: Partial<FakeData> = {}) {
  const transport = createFakeTransport({ ...fakeData(), ...change });
  renderApp(transport, '#/settings');
  const folder = await screen.findByLabelText<HTMLInputElement>('Carpeta de la nota');
  return { transport, folder };
}

const chosen = {
  noteSettings: { automatic: false, folder: FOLDER, hidePrivateNames: true },
  writtenNote: { path: PATH, week: '2026-W53' },
};

describe('weekly note', () => {
  it('starts without folder, without naming private repositories', async () => {
    await section();

    expect(
      screen.getByLabelText<HTMLInputElement>('No nombrar repositorios privados').checked,
    ).toBe(true);
    expect(screen.getByLabelText<HTMLInputElement>('Escribirla sola cada semana').disabled).toBe(
      true,
    );
    fireEvent.click(screen.getByRole('button', { name: 'Escribir ahora' }));
    expect(await screen.findByText(es.errors.noteNotConfigured)).toBeDefined();
  });

  it('validates the folder before saving it', async () => {
    const { transport, folder } = await section();
    fireEvent.change(folder, { target: { value: 'Notas' } });
    fireEvent.submit(folder.closest('form')!);
    expect(await screen.findByText(es.note.folderError)).toBeDefined();
    expect(transport.calls).not.toContain('setPreference');

    fireEvent.change(folder, { target: { value: FOLDER } });
    fireEvent.submit(folder.closest('form')!);
    await waitFor(() => expect(transport.data.noteSettings?.folder).toBe(FOLDER));
    expect(await screen.findByText('Carpeta guardada.')).toBeDefined();
  });

  it('accepts only full paths without parent steps', () => {
    expect(['', FOLDER, '/a/..b'].every(isNoteFolder)).toBe(true);
    expect(['a', '/a/../b', '/a\nb', `/${'a'.repeat(1100)}`].some(isNoteFolder)).toBe(false);
  });

  it('writes now and says where', async () => {
    await section(chosen);
    fireEvent.click(screen.getByRole('button', { name: 'Escribir ahora' }));

    expect(await screen.findByText(PATH)).toBeDefined();
    expect(screen.getByText('Nota de la semana 2026-W53 escrita en:')).toBeDefined();
  });

  it.each(featureErrorCodeSchema.options.filter((code) => code.startsWith('note')))(
    'explains %s with what to do',
    async (code) => {
      const { transport } = await section(chosen);
      transport.failures.writeNote = code;
      fireEvent.click(screen.getByRole('button', { name: 'Escribir ahora' }));

      expect(await screen.findByText(es.errors[code])).toBeDefined();
    },
  );
});
