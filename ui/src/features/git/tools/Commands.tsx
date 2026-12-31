/** Lo que se puede pedir al repositorio abierto sin ir a por su botón: por el teclado o desde la paleta. */
import { useEffect, useRef } from 'react';
import { useTranslation } from 'react-i18next';
import { useSession } from '../../../app/session';
import { draftKey, type Draft } from '../Changes';
import { useGit } from '../context';
import { announceRepo, GIT_COMMANDS, type GitCommand } from './bus';
import { useOpenIn } from './openIn';
import { useShortcuts, type ShortcutAction } from './shortcuts';
import { usePull } from './usePull';
import { useUndoStep } from './useUndoStep';

export function Commands({
  editing,
  onChanges,
}: {
  /** Hay un editor abierto (rebase o conflicto): sus teclas son suyas. */
  editing: boolean;
  /** Pone a la vista los cambios y la caja del commit. */
  onChanges: () => void;
}) {
  const { t } = useTranslation();
  const session = useSession();
  const { state, running, act, ask, say, openReview, applyPatch } = useGit();
  const step = useUndoStep();
  const pull = usePull();
  const openIn = useOpenIn();
  const { repo, head, upstream, remotes, operation, conflicts, unstaged, staged, branches } = state;
  const idle = running === null;
  const current = branches.find((branch) => branch.current);

  const can: Record<GitCommand, boolean> = {
    fetch: idle && remotes.length > 0,
    pull: idle && remotes.length > 0 && upstream !== null,
    push: idle && remotes.length > 0 && current !== undefined,
    branch: idle && head !== null,
    stash: idle && head !== null && repo.changed > 0 && conflicts.length === 0,
    stageAll: idle && unstaged.length > 0,
    undo: idle && state.undo !== null,
    redo: idle && state.redo !== null,
    review: true,
    applyPatch: idle,
    lost: true,
    shortcuts: true,
  };

  const stageCommit = async () => {
    onChanges();
    const draft = session.get(draftKey(repo.id)) as Draft | undefined;
    const nothing = unstaged.length + staged.length === 0;
    if (operation !== null || conflicts.length > 0 || nothing) {
      return;
    }
    if (unstaged.length > 0 && !(await act({ kind: 'stageAll' }))) {
      return;
    }
    // Sin título, o corrigiendo el anterior, se prepara y se deja que la persona mire.
    if (!draft?.subject.trim() || draft.amend) {
      say(t('git.commit.stagedOnly'));
      return;
    }
    const body = draft.body.trim();
    const message = body === '' ? draft.subject.trim() : `${draft.subject.trim()}\n\n${body}`;
    const coAuthors = (draft.coAuthors ?? []).map((person) => person.id);
    await act({ kind: 'commit', message, amend: false, allowSecrets: false, coAuthors });
  };

  const run = (command: ShortcutAction): boolean => {
    if (editing && command !== 'shortcuts') {
      return false;
    }
    if (command === 'openEditor' || command === 'openTerminal') {
      const kind = command === 'openEditor' ? 'editor' : 'terminal';
      openIn.first(repo.id, kind).then(
        (found) => found || say(t(`git.openIn.none.${kind}`)),
        () => say(t('git.openIn.failed')),
      );
      return true;
    }
    if (command === 'stageCommit') {
      if (idle) {
        void stageCommit();
      }
      return true;
    }
    if (!can[command]) {
      return false;
    }
    switch (command) {
      case 'fetch':
        void act({ kind: 'fetch', anyKey: false });
        break;
      case 'pull':
        pull('fastForward');
        break;
      case 'push':
        void act({ kind: 'push', replace: false, anyKey: false, allowSecrets: false });
        break;
      case 'branch':
        ask({ kind: 'newBranch', from: null, fromLabel: repo.branch ?? head!.slice(0, 7) });
        break;
      case 'stash':
        ask({ kind: 'stash' });
        break;
      case 'stageAll':
        void act({ kind: 'stageAll' });
        break;
      case 'undo':
      case 'redo':
        return step.run(command);
      case 'review':
        openReview();
        break;
      case 'applyPatch':
        void applyPatch();
        break;
      case 'lost':
        ask({ kind: 'lost' });
        break;
      case 'shortcuts':
        ask({ kind: 'shortcuts' });
        break;
    }
    return true;
  };
  useShortcuts(run);

  const latest = useRef({ run, can });
  useEffect(() => {
    latest.current = { run, can };
  });
  useEffect(
    () =>
      announceRepo({
        name: repo.name,
        available: () => GIT_COMMANDS.filter((command) => latest.current.can[command]),
        run: (command) => void latest.current.run(command),
      }),
    [repo.name],
  );
  return null;
}
