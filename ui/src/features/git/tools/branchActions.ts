/** Mezclar, unir y recolocar: siempre pasan por el aviso de lo que llegaría. */
import { useTranslation } from 'react-i18next';
import { useGit } from '../context';

export function useBranchActions() {
  const { t } = useTranslation();
  const { state, act, ask } = useGit();
  const current = state.repo.branch ?? t('git.commit.thisBranch');
  return {
    current,
    merge: (branch: string) =>
      ask({
        kind: 'incoming',
        mode: 'merge',
        branch,
        run: () => void act({ kind: 'merge', branch }),
      }),
    squash: (branch: string) =>
      ask({
        kind: 'incoming',
        mode: 'squash',
        branch,
        run: () => void act({ kind: 'squashMerge', branch }),
      }),
    rebase: (onto: string) =>
      ask({
        kind: 'incoming',
        mode: 'rebase',
        branch: onto,
        run: () => void act({ kind: 'rebase', onto }),
      }),
  };
}
