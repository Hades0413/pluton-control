/** Lo de cada día en una fila y en tres grupos: con GitHub, en tu rama y revisar. */
import { ready } from '../../app/ready';
import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Age } from '../../components/Age';
import { Button } from '../../components/Button';
import { ActionButton } from './Action';
import { useGit } from './context';
import styles from './Git.module.css';
import { GitIcon, type GitIconName } from './GitIcon';
import { Menu } from './Menu';
import { TitleAside } from './TitleAside';
import { usePull } from './tools/usePull';
import { useUndoStep } from './tools/useUndoStep';

const OpenInMenu = ready(async () => (await import('./tools/OpenInMenu')).OpenInMenu);

/** «Subir (push)»: en estrecho, la palabra de git sobra a la vista, pero se sigue leyendo en la ayuda del botón. */
function Name({ label }: { label: string }) {
  const at = label.indexOf(' (');
  return at < 0 ? (
    <span>{label}</span>
  ) : (
    <span>
      {label.slice(0, at + 1)}
      <span className={styles['term']}>{label.slice(at + 1)}</span>
    </span>
  );
}

function Tool({
  icon,
  label,
  hint,
  count,
  busy = false,
  busyLabel,
  blocked,
  attached = false,
  shrinks = false,
  compact = false,
  onClick,
}: {
  /** Su texto puede ser largo: cede sitio antes que hacer otra fila. */
  shrinks?: boolean;
  /** Su icono basta cuando la fila va justa; el texto se sigue leyendo en la ayuda y a los lectores. */
  compact?: boolean;
  icon: GitIconName;
  label: string;
  hint: string;
  count?: number | undefined;
  busy?: boolean;
  busyLabel?: string;
  blocked: boolean;
  attached?: boolean;
  onClick: () => void;
}) {
  return (
    <span
      className={
        attached
          ? styles['attached']
          : `${styles['tool']} ${shrinks ? styles['shrinks'] : ''} ${compact ? styles['compact'] : ''}`
      }
    >
      <ActionButton title={hint} blocked={blocked} busy={busy} onClick={onClick}>
        <GitIcon name={icon} />
        <Name label={busy && busyLabel ? busyLabel : label} />
        {count !== undefined && count > 0 && <span className={styles['count']}>{count}</span>}
      </ActionButton>
    </span>
  );
}

export function Toolbar({ onCancel }: { onCancel: () => void }) {
  const { t } = useTranslation();
  const { state, running, act, ask, openReview, applyPatch, say } = useGit();
  const [opening, setOpening] = useState<{ x: number; y: number } | null>(null);
  const { repo, upstream, remotes, head, lastPushed, fetchedAt, branches, conflicts } = state;
  const step = useUndoStep();
  const pull = usePull();
  const blocked = running !== null;
  const current = branches.find((branch) => branch.current);
  const remote =
    running === 'fetch' || running === 'pull' || running === 'push' || running === 'pushTag';
  const noRemote = remotes.length === 0;
  const changes = state.staged.length + state.unstaged.length;

  const push = (replace: boolean) =>
    void act({ kind: 'push', replace, anyKey: false, allowSecrets: false });
  const dropCommit = () => {
    const run = () => void act({ kind: 'undoCommit' });
    if (lastPushed) {
      ask({
        kind: 'confirm',
        title: t('git.confirm.amend.title'),
        body: t('git.confirm.amend.body'),
        go: t('git.confirm.amend.go'),
        run,
      });
    } else {
      run();
    }
  };

  return (
    <div className={styles['box']}>
      <div className={styles['toolbar']} role="group" aria-label={t('git.bar.label')}>
        <span className={styles['cluster']}>
          <Tool
            icon="fetch"
            label={t('git.bar.fetch')}
            hint={t('git.bar.fetchHint')}
            busy={running === 'fetch'}
            busyLabel={t('git.busy.fetch')}
            blocked={blocked || noRemote}
            onClick={() => void act({ kind: 'fetch', anyKey: false })}
          />
          <span className={styles['split']}>
            <Tool
              icon="pull"
              label={t('git.bar.pull')}
              hint={t('git.bar.pullHint')}
              count={repo.behind}
              busy={running === 'pull'}
              busyLabel={t('git.busy.pull')}
              blocked={blocked || noRemote || upstream === null}
              attached
              onClick={() => pull('fastForward')}
            />
            <Menu
              label={t('git.bar.pullModes')}
              disabled={blocked || noRemote || upstream === null}
              attached
              items={[
                { label: t('git.bar.pullFast'), run: () => pull('fastForward') },
                { label: t('git.bar.pullMerge'), run: () => pull('merge') },
                { label: t('git.bar.pullRebase'), run: () => pull('rebase') },
              ]}
            >
              <span className={styles['chevron']} aria-hidden="true" />
            </Menu>
          </span>
          <span className={styles['split']}>
            <Tool
              icon="push"
              label={t(current && upstream === null ? 'git.bar.publish' : 'git.bar.push')}
              hint={t('git.bar.pushHint')}
              count={repo.ahead}
              busy={running === 'push' || running === 'checkDependencies'}
              busyLabel={t(running === 'push' ? 'git.busy.push' : 'git.busy.check')}
              blocked={blocked || noRemote || !current}
              attached
              onClick={() => push(false)}
            />
            <Menu
              label={t('git.bar.pushModes')}
              disabled={blocked || noRemote || upstream === null}
              attached
              items={[
                {
                  label: t('git.bar.pushReplace'),
                  danger: true,
                  run: () =>
                    ask({
                      kind: 'confirm',
                      title: t('git.confirm.replace.title'),
                      body: t('git.confirm.replace.body', { branch: repo.branch }),
                      go: t('git.confirm.replace.go'),
                      run: () => push(true),
                    }),
                },
              ]}
            >
              <span className={styles['chevron']} aria-hidden="true" />
            </Menu>
          </span>
          <Tool
            icon="request"
            label={t('git.bar.pr')}
            hint={t('git.bar.prHint')}
            compact
            blocked={!current || noRemote || head === null}
            onClick={() => ask({ kind: 'pullPreview' })}
          />
          {remote && <ActionButton onClick={onCancel}>{t('git.bar.cancel')}</ActionButton>}
        </span>
        <span className={styles['cluster']}>
          <Tool
            icon="branch"
            label={t('git.bar.branch')}
            hint={t('git.bar.branchHint')}
            blocked={blocked || head === null}
            onClick={() =>
              ask({
                kind: 'newBranch',
                from: null,
                fromLabel: repo.branch ?? head?.slice(0, 7) ?? '',
              })
            }
          />
          <Tool
            icon="stash"
            label={t('git.bar.stash')}
            hint={t('git.bar.stashHint')}
            busy={running === 'stashSave'}
            busyLabel={t('git.busy.generic')}
            blocked={blocked || head === null || changes === 0 || conflicts.length > 0}
            onClick={() => ask({ kind: 'stash' })}
          />
          {(['undo', 'redo'] as const).map((kind) => (
            <Tool
              key={kind}
              icon={kind}
              shrinks={Boolean(state[kind])}
              compact
              label={step.label(kind)}
              hint={state[kind] ? step.label(kind) : t(`git.bar.${kind}None`)}
              busy={running === kind}
              busyLabel={t('git.busy.generic')}
              blocked={blocked || !state[kind]}
              onClick={() => step.run(kind)}
            />
          ))}
        </span>
        <span className={styles['cluster']}>
          <Tool
            icon="shield"
            label={t('git.bar.review')}
            hint={t('git.bar.reviewHint')}
            blocked={false}
            onClick={openReview}
          />
          <span className={styles['tool']}>
            <Menu
              label={t('git.bar.more')}
              items={[
                {
                  label: t('git.bar.undoCommit'),
                  disabled: blocked || head === null,
                  run: dropCommit,
                },
                { label: t('git.bar.lost'), run: () => ask({ kind: 'lost' }) },
                {
                  label: t('git.bar.applyPatch'),
                  disabled: blocked,
                  separate: true,
                  run: () => void applyPatch(),
                },
                {
                  label: t('git.bar.shortcuts'),
                  separate: true,
                  run: () => ask({ kind: 'shortcuts' }),
                },
              ]}
            >
              {t('git.bar.more')}
              <span className={styles['chevron']} aria-hidden="true" />
            </Menu>
          </span>
        </span>
        {/* No es de git: va junto al nombre del repositorio. */}
        <TitleAside>
          <span className={styles['aside']}>
            <Button
              title={repo.folder}
              aria-haspopup="menu"
              aria-expanded={opening !== null}
              onClick={(event) => {
                const at = event.currentTarget.getBoundingClientRect();
                setOpening(opening ? null : { x: at.left, y: at.bottom });
              }}
            >
              <GitIcon name="folder" />
              {t('git.openIn.button')}
            </Button>
            {opening && (
              <OpenInMenu
                id={repo.id}
                path={null}
                folder
                {...opening}
                onError={() => say(t('git.openIn.failed'))}
                onClose={() => setOpening(null)}
              />
            )}
            {!noRemote && (
              <span className={styles['fetched']}>
                {fetchedAt === null ? (
                  t('git.bar.neverFetched')
                ) : (
                  <>
                    {t('git.bar.fetched')} <Age at={fetchedAt} variant="relative" />
                  </>
                )}
              </span>
            )}
          </span>
        </TitleAside>
      </div>
    </div>
  );
}
