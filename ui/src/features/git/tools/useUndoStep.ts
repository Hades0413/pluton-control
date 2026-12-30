/** Deshacer y rehacer: cómo se llama cada botón y qué hace. */
import { useTranslation } from 'react-i18next';
import { useGit } from '../context';

export function useUndoStep() {
  const { t } = useTranslation();
  const { state, running, act, ask } = useGit();
  const label = (kind: 'undo' | 'redo') => {
    const last = state[kind];
    const word = t(`git.bar.${kind}`);
    return last ? `${word}: ${t(`git.step.${last.step}`, { subject: last.subject })}` : word;
  };
  return {
    label,
    /** `false` si no hay nada que hacer ahora. */
    run: (kind: 'undo' | 'redo'): boolean => {
      const last = state[kind];
      if (!last || running !== null) {
        return false;
      }
      const run = () => void act({ kind, token: last.token });
      // Lo que ya está en el remoto lo tienen otros: se pregunta.
      if (last.pushed) {
        ask({
          kind: 'confirm',
          title: label(kind),
          body: t('git.confirm.undo.body'),
          go: t(`git.bar.${kind}`),
          run,
        });
      } else {
        run();
      }
      return true;
    },
  };
}
