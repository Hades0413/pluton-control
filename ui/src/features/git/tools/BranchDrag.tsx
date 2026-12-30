/**
 * Arrastrar una rama sobre otra (en el panel o en las etiquetas del historial). Con eventos de puntero, sin bibliotecas.
 * Al soltar se abre una lista con lo que se puede hacer; lo mismo está en el «⋯» de cada rama, que va con teclado.
 */
import { useEffect, useState, type RefObject } from 'react';
import { useTranslation } from 'react-i18next';
import { useGit } from '../context';
import { FloatingMenu, type MenuItem } from '../Menu';
import { useBranchActions } from './branchActions';
import { useAncestors } from './commitItems';
import styles from './BranchDrag.module.css';

/** Lo que hay que mover para que cuente como arrastrar y no como clic. */
const SLACK = 6;

interface Drop {
  source: string;
  target: string;
  x: number;
  y: number;
}

const branchAt = (target: EventTarget | null) =>
  target instanceof Element ? target.closest<HTMLElement>('[data-branch]') : null;

function useDrag(area: RefObject<HTMLElement | null>, onDrop: (drop: Drop) => void) {
  useEffect(() => {
    const element = area.current;
    if (!element) {
      return;
    }
    let from: { name: string; x: number; y: number } | null = null;
    let ghost: HTMLElement | null = null;
    let over: HTMLElement | null = null;

    const aim = (next: HTMLElement | null) => {
      over?.removeAttribute('data-drop');
      over = next;
      over?.setAttribute('data-drop', '');
    };
    const stop = () => {
      from = null;
      aim(null);
      ghost?.remove();
      ghost = null;
      element.removeAttribute('data-pressing');
      window.removeEventListener('pointermove', move);
      window.removeEventListener('pointerup', up);
      window.removeEventListener('pointercancel', stop);
      window.removeEventListener('keydown', key, true);
    };
    const move = (event: PointerEvent) => {
      if (!from) {
        return;
      }
      if (!ghost) {
        if (Math.hypot(event.clientX - from.x, event.clientY - from.y) < SLACK) {
          return;
        }
        ghost = document.body.appendChild(document.createElement('span'));
        ghost.className = styles['ghost']!;
        ghost.setAttribute('aria-hidden', 'true');
        ghost.textContent = from.name;
      }
      ghost.style.left = `${event.clientX}px`;
      ghost.style.top = `${event.clientY}px`;
      const target = branchAt(event.target);
      aim(target && target.dataset['branch'] !== from.name ? target : null);
    };
    const up = (event: PointerEvent) => {
      const dragged = ghost !== null;
      const source = from?.name;
      const target = over?.dataset['branch'];
      stop();
      if (!dragged) {
        return;
      }
      // El clic que sigue a soltar no elige nada.
      const swallow = (click: Event) => {
        click.stopPropagation();
        click.preventDefault();
      };
      window.addEventListener('click', swallow, { capture: true, once: true });
      setTimeout(() => window.removeEventListener('click', swallow, true));
      if (source !== undefined && target !== undefined) {
        onDrop({ source, target, x: event.clientX, y: event.clientY });
      }
    };
    const key = (event: KeyboardEvent) => {
      if (event.key === 'Escape') {
        event.preventDefault();
        event.stopPropagation();
        stop();
      }
    };
    const down = (event: PointerEvent) => {
      const name = branchAt(event.target)?.dataset['branch'];
      // Con el dedo se desplaza la lista: para eso está el «⋯».
      if (event.button !== 0 || event.pointerType === 'touch' || name === undefined) {
        return;
      }
      stop();
      from = { name, x: event.clientX, y: event.clientY };
      element.setAttribute('data-pressing', '');
      window.addEventListener('pointermove', move);
      window.addEventListener('pointerup', up);
      window.addEventListener('pointercancel', stop);
      window.addEventListener('keydown', key, true);
    };
    element.addEventListener('pointerdown', down);
    return () => {
      stop();
      element.removeEventListener('pointerdown', down);
    };
  }, [area, onDrop]);
}

export function BranchDrag({ area }: { area: RefObject<HTMLElement | null> }) {
  const { t } = useTranslation();
  const { state, running, act, openRebase } = useGit();
  const actions = useBranchActions();
  const ancestors = useAncestors();
  const [drop, setDrop] = useState<Drop | null>(null);
  const [dropped] = useState(() => (next: Drop) => setDrop(next));
  useDrag(area, dropped);

  if (!drop) {
    return null;
  }
  const current = state.repo.branch;
  const local = (name: string) => state.branches.some((each) => each.name === name);
  const shaOf = (name: string) =>
    [...state.branches, ...state.remoteBranches].find((each) => each.name === name)?.sha;
  const blocked = running !== null || state.operation !== null;
  const names = { source: drop.source, target: drop.target };
  const items: MenuItem[] = [];
  if (drop.target === current) {
    items.push(
      {
        label: t('git.drag.merge', names),
        disabled: blocked,
        run: () => actions.merge(drop.source),
      },
      {
        label: t('git.drag.squash', names),
        disabled: blocked,
        run: () => actions.squash(drop.source),
      },
    );
  } else if (drop.source === current) {
    items.push({
      label: t('git.drag.rebase', names),
      disabled: blocked,
      run: () => actions.rebase(drop.target),
    });
    const sha = shaOf(drop.target);
    if (sha !== undefined && sha !== state.head && ancestors.has(sha)) {
      items.push({
        label: t('git.refs.interactive', { name: drop.target }),
        disabled: blocked,
        run: () => openRebase(sha),
      });
    }
  }
  // Git solo mezcla o recoloca la rama en la que se está: para otra pareja, primero hay que cambiar.
  const note = items.length === 0 ? t('git.drag.onlyCurrent', { branch: current }) : undefined;
  if (note) {
    for (const name of [drop.target, drop.source].filter(local)) {
      items.push({
        label: t('git.drag.switch', { name }),
        disabled: blocked,
        run: () => void act({ kind: 'switchBranch', name }),
      });
    }
  }

  return (
    <FloatingMenu
      label={t('git.drag.menu', names)}
      items={items}
      note={note}
      x={drop.x}
      y={drop.y}
      onClose={() => setDrop(null)}
    />
  );
}
