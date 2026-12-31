/** Los cambios sin guardar: lo que no irá en el commit, lo que sí, y la caja para guardarlo. */
import {
  lazy,
  Suspense,
  useEffect,
  useId,
  useRef,
  useState,
  type KeyboardEvent,
  type RefObject,
} from 'react';
import { useTranslation } from 'react-i18next';
import { ready } from '../../app/ready';
import { useSessionState } from '../../app/session';
import type { GitFile } from '../../bindings/GitFile';
import type { GitPerson } from '../../bindings/GitPerson';
import type { IgnoreScope } from '../../bindings/IgnoreScope';
import { Button } from '../../components/Button';
import { Checkbox } from '../../components/Checkbox';
import { Explain } from '../help/Help';
import field from '../../components/Field.module.css';
import { ActionButton } from './Action';
import styles from './Changes.module.css';
import { useGit, type FileChoice } from './context';
import { FileRow, gitLetter, ignoreTargets, splitPath } from './FileRows';
import { Menu, type MenuItem } from './Menu';

// Solo con todo guardado: va aparte, y se trae ya al abrir el repositorio.
export const CleanState = ready(async () => (await import('./CleanState')).CleanState);

// Lista al primer uso: se trae al pintar los archivos.
const IgnoreTracked = ready(async () => (await import('./tools/IgnoreTracked')).IgnoreTracked);
const CommitExtras = lazy(async () => ({
  default: (await import('./tools/CommitExtras')).CommitExtras,
}));
const OpenInMenu = lazy(async () => ({
  default: (await import('./tools/OpenInMenu')).OpenInMenu,
}));
type Ignoring = import('./tools/IgnoreTracked').Ignoring;

const TITLE = 72;
/** Filas que se dibujan de una vez: miles a la vez gastan memoria y nadie las lee. */
const ROWS = 200;

export interface Draft {
  subject: string;
  body: string;
  amend: boolean;
  coAuthors?: readonly GitPerson[];
}

export const draftKey = (id: string) => `git.draft.${id}`;
const EMPTY: Draft = { subject: '', body: '', amend: false };
/** Ni carpetas enteras ni archivos en conflicto: git no puede guardar copia de ellos. */
const discardable = ({ path, status }: GitFile) => !path.endsWith('/') && status !== 'conflicted';

function useDiscard() {
  const { t } = useTranslation();
  const { act, ask } = useGit();
  return (paths: string[]) =>
    ask({
      kind: 'confirm',
      title: t('git.confirm.discard.title'),
      body: t('git.confirm.discard.body', { count: paths.length }),
      go: t('git.confirm.discard.go'),
      run: () => void act({ kind: 'discard', paths }),
    });
}

function useFileMenu(ignore: (ignoring: Ignoring) => void, openIn: (path: string) => void) {
  const { t } = useTranslation();
  const { running, act, say } = useGit();
  return ({ path, status }: GitFile): MenuItem[] => {
    const names = ignoreTargets(path);
    const tracked = status !== 'untracked';
    const scopes: IgnoreScope[] = ['file'];
    if (names.extension !== '') {
      scopes.push('extension');
    }
    if (splitPath(path)[0] !== '') {
      scopes.push('folder');
    }
    return [
      { label: t('git.openIn.button'), disabled: status === 'deleted', run: () => openIn(path) },
      ...scopes.map((scope) => ({
        label: `${t(`git.ignoring.item.${scope}`, names)}${tracked ? '…' : ''}`,
        disabled: running !== null,
        run: () =>
          tracked
            ? ignore({ path, scope })
            : void act({ kind: 'ignore', path, scope, untrack: false }),
      })),
      {
        label: t('git.ignoring.copy'),
        run: () =>
          void Promise.resolve()
            .then(() => navigator.clipboard.writeText(path))
            .then(
              () => say(t('copy.copied')),
              () => say(t('copy.copyFailed')),
            ),
      },
    ];
  };
}

function Files({
  area,
  files,
  selected,
}: {
  area: 'unstaged' | 'staged';
  files: readonly GitFile[];
  selected: FileChoice | null;
}) {
  const { t } = useTranslation();
  const { running, act, openFile } = useGit();
  const discard = useDiscard();
  const [ignoring, setIgnoring] = useState<Ignoring | null>(null);
  const [shown, setShown] = useState(ROWS);
  const { state, say } = useGit();
  useEffect(() => {
    void IgnoreTracked.preload();
  }, []);
  const [opening, setOpening] = useState<{ path: string; x: number; y: number } | null>(null);
  const fileMenu = useFileMenu(setIgnoring, (path) => {
    // El foco está en el «⋯» de la fila: la lista sale debajo.
    const at = document.activeElement?.getBoundingClientRect();
    setOpening({ path, x: at?.left ?? 0, y: at?.bottom ?? 0 });
  });
  const staged = area === 'staged';
  const blocked = running !== null;
  return (
    <>
      <ul>
        {files.slice(0, shown).map((file) => {
          const { path, status, sensitive } = file;
          const choice = { path, source: area };
          return (
            <FileRow
              key={path}
              path={path}
              status={status}
              letter={gitLetter(status)}
              word={t(`git.changes.status.${status}`)}
              sensitive={sensitive}
              selected={selected?.path === path && selected.source === area}
              onOpen={() => openFile(choice)}
              items={[
                { label: t('git.changes.open'), run: () => openFile(choice) },
                { label: t('git.changes.fileHistory'), run: () => openFile(choice, 'history') },
                { label: t('git.changes.blame'), run: () => openFile(choice, 'blame') },
                ...fileMenu(file),
                ...(staged || !discardable(file)
                  ? []
                  : [
                      {
                        label: t('git.changes.discard'),
                        danger: true,
                        disabled: blocked,
                        run: () => discard([path]),
                      },
                    ]),
              ]}
            >
              <ActionButton
                aria-label={t(staged ? 'git.changes.unstageFile' : 'git.changes.stageFile', {
                  path,
                })}
                blocked={blocked}
                onClick={() => void act({ kind: staged ? 'unstage' : 'stage', paths: [path] })}
              >
                {t(staged ? 'git.changes.unstage' : 'git.changes.stage')}
              </ActionButton>
            </FileRow>
          );
        })}
      </ul>
      {files.length > shown && (
        <Button onClick={() => setShown(shown + ROWS)}>
          {t('git.changes.showMore', { count: files.length - shown })}
        </Button>
      )}
      <Suspense>
        {ignoring && <IgnoreTracked {...ignoring} onClose={() => setIgnoring(null)} />}
        {opening && (
          <OpenInMenu
            id={state.repo.id}
            {...opening}
            onError={() => say(t('git.openIn.failed'))}
            onClose={() => setOpening(null)}
          />
        )}
      </Suspense>
    </>
  );
}

/** Al corregir se parte del mensaje que tenía; lo ya escrito no se pisa. */
function amending(draft: Draft, lastMessage: string | null): Draft {
  const [first = '', ...rest] = (lastMessage ?? '').split('\n');
  return draft.subject === '' && draft.body === ''
    ? { subject: first, body: rest.join('\n').trim(), amend: true }
    : { ...draft, amend: true };
}

function CommitBox({ focusRef }: { focusRef: RefObject<boolean> }) {
  const { t } = useTranslation();
  const { state, running, act, commitAndPush, ask } = useGit();
  const [mode, setMode] = useSessionState<'save' | 'push'>('git.commitMode', 'save');
  // La plantilla y las personas se piden cuando se va a escribir.
  const [writing, setWriting] = useState(false);
  const { repo, staged, truncated, author, signs, lastMessage, lastPushed, head, operation } =
    state;
  const [draft, setDraft] = useSessionState(draftKey(repo.id), EMPTY);
  const subjectId = useId();
  const bodyId = useId();
  const hintId = useId();
  const branch = repo.branch ?? t('git.commit.thisBranch');
  const canPush = state.remotes.length > 0 && repo.branch !== null;
  const unpublished = state.upstream === null;
  const pushing = canPush && mode === 'push';
  const { subject, body, amend } = draft;
  // Al corregir, un mensaje vacío conserva el que había.
  const keeps = amend && subject.trim() === '' && body.trim() === '';
  const missing =
    staged.length === 0 && !amend
      ? 'needFiles'
      : subject.trim() === '' && !keeps
        ? 'needMessage'
        : null;
  const ready = missing === null && running === null;

  const save = () => {
    if (!ready) {
      return;
    }
    const message = body.trim() === '' ? subject.trim() : `${subject.trim()}\n\n${body.trim()}`;
    const commit = {
      kind: 'commit',
      message,
      amend,
      allowSecrets: false,
      coAuthors: (draft.coAuthors ?? []).map((person) => person.id),
    } as const;
    const run = () => void (pushing ? commitAndPush(commit) : act(commit));
    if (amend && lastPushed) {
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
  const onKeyDown = (event: KeyboardEvent) => {
    if (event.key === 'Enter' && (event.ctrlKey || event.metaKey)) {
      event.preventDefault();
      save();
    }
  };

  // A medias de una mezcla o un rebase se termina con «Continuar», no con un commit suelto.
  if (operation !== null) {
    return (
      <p className={`${styles['commit']} ${styles['hint']}`}>{t('git.commit.duringOperation')}</p>
    );
  }

  return (
    <div className={styles['commit']} role="group" aria-label={t('git.commit.title')}>
      <div className={field['field']}>
        <span className={styles['labelRow']}>
          <label htmlFor={subjectId}>{t('git.commit.subject')}</label>
          <span className={styles['count']} data-long={subject.length > TITLE || undefined}>
            {t(subject.length > TITLE ? 'git.commit.long' : 'git.commit.count', {
              count: subject.length,
            })}
          </span>
        </span>
        <input
          id={subjectId}
          // Se llega desde «Corregir el último commit»: a escribir.
          ref={(input) => {
            if (input && focusRef.current) {
              focusRef.current = false;
              input.focus();
            }
          }}
          className={field['input']}
          value={subject}
          placeholder={t('git.commit.placeholder')}
          autoComplete="off"
          onFocus={() => setWriting(true)}
          onKeyDown={onKeyDown}
          onChange={(event) => setDraft({ ...draft, subject: event.target.value })}
        />
      </div>
      <div className={field['field']}>
        <label htmlFor={bodyId}>{t('git.commit.body')}</label>
        <textarea
          id={bodyId}
          className={`${field['input']} ${styles['body']}`}
          rows={1}
          value={body}
          onKeyDown={onKeyDown}
          onChange={(event) => setDraft({ ...draft, body: event.target.value })}
        />
      </div>
      <div className={styles['extras']}>
        <Suspense>
          <CommitExtras
            id={repo.id}
            wanted={writing}
            empty={subject.trim() === '' && body.trim() === ''}
            chosen={draft.coAuthors ?? []}
            onChosen={(coAuthors) => setDraft({ ...draft, coAuthors })}
            onTemplate={(text) => {
              const [first = '', ...rest] = text.split('\n');
              setDraft({ ...draft, subject: first, body: rest.join('\n').trim() });
            }}
          />
        </Suspense>
        <Checkbox
          label={t('git.commit.amend')}
          checked={amend}
          disabled={head === null}
          onChange={(next) => {
            // Al desmarcar sin haber tocado el mensaje, se quita.
            const [first = ''] = (lastMessage ?? '').split('\n');
            if (next) {
              setDraft(amending(draft, lastMessage));
            } else {
              setDraft(subject === first ? EMPTY : { ...draft, amend: false });
            }
          }}
        />
        {amend && lastMessage === null && (
          <p className={styles['hint']}>{t('git.commit.hiddenMessage')}</p>
        )}
      </div>
      <div className={styles['save']}>
        <ActionButton
          variant="primary"
          aria-describedby={hintId}
          aria-keyshortcuts="Control+Enter"
          blocked={!ready}
          busy={running === 'commit'}
          onClick={save}
        >
          {running === 'commit'
            ? t('git.busy.commit')
            : pushing
              ? t(
                  unpublished
                    ? 'git.commit.savePublish'
                    : amend
                      ? 'git.commit.amendPush'
                      : 'git.commit.savePush',
                  { branch },
                )
              : amend
                ? t('git.commit.amendSave', { branch })
                : staged.length === 0
                  ? t('git.commit.saveNone', { branch })
                  : truncated
                    ? t('git.commit.saveAll', { branch })
                    : t('git.commit.save', { count: staged.length, branch })}
        </ActionButton>
        {canPush && (
          <Menu
            label={t('git.commit.modes')}
            items={[
              {
                label: t('git.commit.modeSave'),
                checked: mode === 'save',
                run: () => setMode('save'),
              },
              {
                label: t(unpublished ? 'git.commit.modePublish' : 'git.commit.modePush'),
                checked: mode === 'push',
                run: () => setMode('push'),
              },
            ]}
          >
            <span className={styles['chevron']} aria-hidden="true" />
          </Menu>
        )}
      </div>
      <p id={hintId} className={`${styles['hint']} ${styles['steady']}`}>
        {missing ? t(`git.commit.${missing}`) : t('git.commit.shortcut')}
        {author !== null && ` ${t(signs ? 'git.commit.signs' : 'git.commit.as', { author })}`}
      </p>
      <div className={styles['explain']}>
        <Explain term="commit" />
      </div>
    </div>
  );
}

export function Changes({ selected }: { selected: FileChoice | null }) {
  const { t } = useTranslation();
  const { state, running, act, openConflict, openFile } = useGit();
  const discard = useDiscard();
  const { staged, unstaged, conflicts, truncated } = state;
  const blocked = running !== null;
  // Git tiene más de los que llegan aquí: el número es un mínimo.
  const total = (files: readonly GitFile[]) =>
    `${files.length}${truncated && files.length > 0 ? '+' : ''}`;
  const unstagedId = useId();
  const stagedId = useId();
  const clean = staged.length + unstaged.length + conflicts.length === 0;
  const [draft, setDraft] = useSessionState(draftKey(state.repo.id), EMPTY);
  const focusRef = useRef(false);

  // Sin nada que guardar, el formulario sobra: se enseña qué queda por hacer.
  if (clean && state.operation === null && !draft.amend) {
    return (
      <div className={styles['changes']}>
        <Suspense>
          <CleanState
            onAmend={() => {
              focusRef.current = true;
              setDraft(amending(draft, state.lastMessage));
            }}
          />
        </Suspense>
      </div>
    );
  }

  return (
    <div className={styles['changes']}>
      <div className={styles['lists']}>
        {clean && <p className={styles['clean']}>{t('git.changes.clean')}</p>}
        {conflicts.length > 0 && (
          <section aria-label={t('git.changes.conflicts')}>
            <div className={styles['head']}>
              <h3>
                {t('git.changes.conflicts')}{' '}
                <span className={styles['total']}>{conflicts.length}</span>
              </h3>
            </div>
            <ul>
              {conflicts.map(({ path, status }) => (
                <FileRow
                  key={path}
                  path={path}
                  status={status}
                  letter={gitLetter(status)}
                  word={t('git.changes.status.conflicted')}
                  selected={selected?.path === path}
                  onOpen={() => openConflict(path)}
                  items={[
                    { label: t('git.conflictView.open'), run: () => openConflict(path) },
                    {
                      label: t('git.changes.open'),
                      run: () => openFile({ path, source: 'unstaged' }),
                    },
                  ]}
                />
              ))}
            </ul>
          </section>
        )}
        {!clean && (
          <>
            <section aria-labelledby={unstagedId}>
              <div className={styles['head']}>
                <h3 id={unstagedId}>
                  {t('git.changes.unstaged')}{' '}
                  <span className={styles['total']}>{total(unstaged)}</span>
                </h3>
                {unstaged.length > 0 && (
                  <span className={styles['all']}>
                    <ActionButton blocked={blocked} onClick={() => void act({ kind: 'stageAll' })}>
                      {t('git.changes.stageAll')}
                    </ActionButton>
                    {unstaged.some(discardable) && (
                      <Menu
                        label={t('git.changes.moreUnstaged')}
                        items={[
                          {
                            label: t('git.changes.discardAll'),
                            danger: true,
                            disabled: blocked,
                            run: () =>
                              discard(unstaged.filter(discardable).map((file) => file.path)),
                          },
                        ]}
                      />
                    )}
                  </span>
                )}
              </div>
              {unstaged.length === 0 ? (
                <p className={styles['none']}>
                  {t(truncated ? 'git.changes.noneSeen' : 'git.changes.noneUnstaged')}
                </p>
              ) : (
                <Files area="unstaged" files={unstaged} selected={selected} />
              )}
            </section>
            <section aria-labelledby={stagedId}>
              <div className={styles['head']}>
                <h3 id={stagedId}>
                  {t('git.changes.staged')} <span className={styles['total']}>{total(staged)}</span>
                </h3>
                {staged.length > 0 && (
                  <ActionButton blocked={blocked} onClick={() => void act({ kind: 'unstageAll' })}>
                    {t('git.changes.unstageAll')}
                  </ActionButton>
                )}
              </div>
              {staged.length === 0 ? (
                <p className={styles['none']}>
                  {t(truncated ? 'git.changes.noneSeen' : 'git.changes.noneStaged')}
                </p>
              ) : (
                <Files area="staged" files={staged} selected={selected} />
              )}
            </section>
          </>
        )}
        {truncated && <p className={styles['none']}>{t('git.changes.truncated')}</p>}
      </div>
      <CommitBox focusRef={focusRef} />
    </div>
  );
}
