/** Los atajos de «Git local»: la lista que se enseña y qué pide cada combinación. */
import { useEffect, useRef } from 'react';
import type { GitCommand } from './bus';

export type ShortcutAction = GitCommand | 'stageCommit' | 'openEditor' | 'openTerminal';

/** Para la hoja: qué hace y las teclas, por orden. */
export const SHORTCUTS = [
  ['branch', 'Ctrl', 'B'],
  ['stageAll', 'Ctrl', 'Shift', 'S'],
  ['stageCommit', 'Ctrl', 'Shift', 'Enter'],
  ['commit', 'Ctrl', 'Enter'],
  ['undo', 'Ctrl', 'Z'],
  ['redo', 'Ctrl', 'Shift', 'Z'],
  ['move', 'J', 'K'],
  ['mark', 'Ctrl', 'Click'],
  ['compare', 'Shift', 'Click'],
  ['search', '/'],
  ['siblings', 'Alt', '1…9'],
  ['openEditor', 'Ctrl', 'Shift', 'A'],
  ['openTerminal', 'Ctrl', 'Ñ'],
  ['shortcuts', '?'],
] as const;

/** Donde Ctrl+Z, J o ? ya significan otra cosa: escribiendo. */
const TYPING =
  'textarea, select, [contenteditable=""], [contenteditable="true"], input:not([type="checkbox"]):not([type="radio"])';

function actionFor(event: KeyboardEvent, typing: boolean): ShortcutAction | null {
  const control = (event.ctrlKey || event.metaKey) && !event.altKey;
  const key = event.key.toLowerCase();
  // Guardar funciona también desde el mensaje: es donde se está.
  if (control && event.shiftKey && key === 'enter') {
    return 'stageCommit';
  }
  if (control && event.shiftKey && key === 'a') {
    return 'openEditor';
  }
  // La tecla junto al 1 en un teclado inglés; en el español, la Ñ.
  if (control && !event.shiftKey && (key === 'ñ' || key === '`' || event.code === 'Backquote')) {
    return 'openTerminal';
  }
  if (typing) {
    return null;
  }
  if (control) {
    if (key === 'z') {
      return event.shiftKey ? 'redo' : 'undo';
    }
    if (key === 'b' && !event.shiftKey) {
      return 'branch';
    }
    return key === 's' && event.shiftKey ? 'stageAll' : null;
  }
  return event.key === '?' && !event.altKey ? 'shortcuts' : null;
}

/** `run` devuelve si ha hecho algo: solo entonces se queda con la tecla. */
export function useShortcuts(run: (action: ShortcutAction) => boolean): void {
  const latest = useRef(run);
  useEffect(() => {
    latest.current = run;
  });
  useEffect(() => {
    const listener = (event: KeyboardEvent) => {
      // Con un diálogo abierto, las teclas son suyas.
      if (event.repeat || document.querySelector('dialog[open]')) {
        return;
      }
      const target = event.target instanceof Element ? event.target : null;
      const action = actionFor(event, target?.closest(TYPING) != null);
      if (action && latest.current(action)) {
        event.preventDefault();
        event.stopPropagation();
      }
    };
    // En captura: Ctrl+Mayús+Intro no debe llegar antes a la caja del commit.
    window.addEventListener('keydown', listener, true);
    return () => window.removeEventListener('keydown', listener, true);
  }, []);
}
