/** Lo que se puede hacer con un commit: lo mismo desde su detalle y desde el botón derecho en el historial. */
import { useMemo } from 'react';
import { useTranslation } from 'react-i18next';
import { useTransport } from '../../../transport/transport';
import { useGit } from '../context';
import type { MenuItem } from '../Menu';
import { useHistory } from '../queries';
import { reachable } from './graph';

export interface CommitTarget {
  sha: string;
  message: string;
  parents: readonly string[];
}

/** Los antepasados de lo que hay abierto (él incluido). */
export function useAncestors(): ReadonlySet<string> {
  const { state } = useGit();
  const commits = useHistory(state).data?.commits;
  return useMemo(
    () => reachable(commits ?? [], state.head === null ? [] : [state.head]),
    [commits, state.head],
  );
}

export function useCommitItems() {
  const { t } = useTranslation();
  const { state, running, act, ask, openRebase, openCompare, compareFrom, say } = useGit();
  const transport = useTransport();
  const ancestors = useAncestors();
  const branch = state.repo.branch ?? t('git.commit.thisBranch');
  const blocked = running !== null || state.operation !== null;

  return ({ sha, message, parents }: CommitTarget): MenuItem[] => {
    const base = parents[0];
    return [
      {
        label: t('git.detail.branch'),
        disabled: running !== null,
        run: () => ask({ kind: 'newBranch', from: sha, fromLabel: sha.slice(0, 7) }),
      },
      {
        label: t('git.detail.tag'),
        disabled: running !== null,
        run: () => ask({ kind: 'tag', sha }),
      },
      {
        label: t('git.detail.cherryPick', { branch }),
        disabled: blocked || sha === state.head,
        run: () => void act({ kind: 'cherryPick', sha }),
      },
      {
        separate: true,
        label: t('git.detail.rebaseHere'),
        disabled: blocked || base === undefined || !ancestors.has(sha),
        run: () => openRebase(base!),
      },
      {
        label: t('git.detail.revert'),
        disabled: blocked,
        run: () => void act({ kind: 'revert', sha }),
      },
      {
        label: t('git.detail.reset'),
        danger: true,
        disabled: blocked || sha === state.head,
        run: () => ask({ kind: 'reset', sha, message, branch }),
      },
      { separate: true, label: t('git.detail.compareFolder'), run: () => openCompare(sha, null) },
      { label: t('git.detail.compareWith'), run: () => compareFrom(sha) },
      {
        separate: true,
        label: t('git.detail.copy'),
        run: () =>
          void Promise.resolve()
            .then(() => navigator.clipboard.writeText(sha))
            .then(
              () => say(t('copy.copied')),
              () => say(t('copy.copyFailed')),
            ),
      },
      {
        label: t('git.detail.patch'),
        // Una mezcla no tiene parche propio.
        disabled: parents.length > 1,
        run: () =>
          void transport.savePatch(state.repo.id, sha).then(
            (file) => file !== null && say(t('git.patch.saved', { file })),
            () => say(t('git.patch.notSaved')),
          ),
      },
    ];
  };
}
