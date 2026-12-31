/**
 * Un repositorio abierto: acciones arriba, avisos, y tres zonas (ramas, historial o archivo, y cambios o commit). Si no
 * caben las tres, se ven por pestañas. Aquí se actúa: una sola acción a la vez, y lo que devuelve es el estado nuevo.
 */
import {
  lazy,
  Suspense,
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  type RefObject,
} from 'react';
import { useTranslation } from 'react-i18next';
import { ready } from '../../app/ready';
import { useSessionState } from '../../app/session';
import type { GitState } from '../../bindings/GitState';
import { Button } from '../../components/Button';
import { Loading } from '../../components/States';
import { Tabs } from '../../components/Tabs';
import { errorCode, useTransport } from '../../transport/transport';
import { Changes, CleanState } from './Changes';
import { GitContext, type FileChoice, type FileView as View, type GitRepo } from './context';
import type { Ask } from './Dialogs';
import { CHANGES, History, type Reveal } from './History';
import { GitError, ProblemText } from './Problem';
import { useGitState } from './queries';
import { Refs } from './Refs';
import { TitleAside } from './TitleAside';
import { Toolbar } from './Toolbar';
import { Highlight, HighlightContext } from './tools/highlight';
import { REVIEW_NOW } from './tools/reviewAll';
import { useActions, type Held } from './tools/useActions';
import { useFill } from './useFill';
import styles from './Workspace.module.css';

// Lo que solo se usa al abrir algo va aparte: la pantalla arranca con lo que se ve.
const BranchDrag = lazy(async () => ({
  default: (await import('./tools/BranchDrag')).BranchDrag,
}));
// Lo que se abre con un clic: se trae ya pintado el repositorio, y al pulsar no hay que esperar.
const CommitPanel = ready(async () => (await import('./CommitPanel')).CommitPanel);
const Splitter = ready(async () => (await import('./Splitter')).Splitter);
const Dialogs = ready(async () => (await import('./Dialogs')).Dialogs);
const FileView = ready(async () => (await import('./FileView')).FileView);
const Operation = lazy(async () => ({ default: (await import('./Operation')).Operation }));
const Problem = lazy(async () => ({ default: (await import('./ProblemBanner')).Problem }));
const Commands = lazy(async () => ({ default: (await import('./tools/Commands')).Commands }));
const CompareView = lazy(async () => ({
  default: (await import('./tools/CompareView')).CompareView,
}));
const RebaseView = lazy(async () => ({
  default: (await import('./rebase/RebaseView')).RebaseView,
}));
const ReviewView = ready(async () => (await import('./review/ReviewView')).ReviewView);
const ConflictView = lazy(async () => ({
  default: (await import('./conflict/ConflictView')).ConflictView,
}));

type Tab = 'changes' | 'history' | 'refs';

/** Lo que ocupa el centro en lugar del historial, además de un archivo. */
type Overlay =
  | { kind: 'rebase'; base: string }
  | { kind: 'conflict'; path: string }
  | { kind: 'compare'; from: string; to: string | null }
  | { kind: 'review'; held?: Held };

/** La revisión se queda debajo mientras se mira uno de sus archivos. */
const keepReview = (overlay: Overlay | null) => (overlay?.kind === 'review' ? overlay : null);

function Open({
  state,
  actions,
  heldRef,
}: {
  state: GitState;
  actions: ReturnType<typeof useActions>;
  heldRef: RefObject<((held: Held) => void) | null>;
}) {
  const { t } = useTranslation();
  const transport = useTransport();
  const { id } = state.repo;
  const { running, failure, broken, done, act, commitAndPush, addWorktree, applyPatch, dismiss } =
    actions;
  const [picked, setPicked] = useSessionState<string>(`git.picked.${id}`, CHANGES);
  const [tab, setTab] = useSessionState<Tab>('git.tab', 'changes');
  const [file, setFile] = useState<FileChoice | null>(null);
  const [view, setView] = useState<View>('diff');
  const [ask, setAsk] = useState<Ask | null>(null);
  const [reveal, setReveal] = useState<Reveal | null>(null);
  const [wanted, setWanted] = useSessionState<string | null>(REVIEW_NOW, null);
  // Desde «Revisar seguridad» de todos se llega ya a la revisión.
  const [overlay, setOverlay] = useState<Overlay | null>(() =>
    wanted === id ? { kind: 'review' } : null,
  );
  const [comparing, setComparing] = useState<string | null>(null);
  const [note, setNote] = useState<string | null>(null);
  const [highlight] = useState(() => new Highlight());
  const panes = useRef<HTMLDivElement>(null);
  useFill(panes);

  /** De una en una: si una no se puede, las demás siguen en «Guardado aparte». */
  const bringBack = async (copies: readonly string[]) => {
    for (const sha of copies) {
      if (!(await act({ kind: 'stashApply', sha, remove: true }))) {
        return;
      }
    }
  };
  const openFile = useCallback(
    (choice: FileChoice, next: View = 'diff') => {
      setOverlay(keepReview);
      setFile(choice);
      setView(next);
      setTab('history');
    },
    [setTab],
  );
  const openCommit = useCallback(
    (sha: string) => {
      setPicked(sha);
      setFile(null);
      setOverlay(null);
      setReveal({ sha });
      setTab('changes');
    },
    [setPicked, setTab],
  );
  const show = useCallback(
    (sha: string) => {
      setPicked(sha);
      setFile(null);
      setOverlay(null);
      setReveal({ sha });
      setTab('history');
    },
    [setPicked, setTab],
  );
  const open = useCallback(
    (next: Overlay) => {
      setOverlay(next);
      setFile(null);
      setComparing(null);
      setTab('history');
    },
    [setTab],
  );
  useEffect(() => {
    for (const piece of [CommitPanel, FileView, Dialogs, CleanState, Splitter]) {
      void piece.preload();
    }
  }, []);
  const openRebase = useCallback((base: string) => open({ kind: 'rebase', base }), [open]);
  const openConflict = useCallback((path: string) => open({ kind: 'conflict', path }), [open]);
  const openReview = useCallback(() => open({ kind: 'review' }), [open]);
  useEffect(() => {
    if (wanted !== null) {
      setWanted(null);
    }
  }, [wanted, setWanted]);
  // Una subida parada abre la revisión, venga del botón, del atajo o de la paleta.
  useEffect(() => {
    heldRef.current = (held) => open({ kind: 'review', held });
    return () => {
      heldRef.current = null;
    };
  }, [heldRef, open]);
  const openCompare = useCallback(
    (from: string, to: string | null) => open({ kind: 'compare', from, to }),
    [open],
  );
  const compareFrom = useCallback(
    (sha: string) => {
      setComparing(sha);
      setFile(null);
      setOverlay(null);
      setTab('history');
    },
    [setTab],
  );
  const select = useCallback(
    (sha: string) => {
      if (comparing !== null && sha !== comparing) {
        openCompare(comparing, sha === CHANGES ? null : sha);
      } else {
        setPicked(sha);
        setTab('changes');
      }
    },
    [comparing, openCompare, setPicked, setTab],
  );
  const stopComparing = useCallback(() => setComparing(null), []);
  const say = useCallback((message: string) => setNote(message), []);
  const closeFile = () => {
    setFile(null);
    setOverlay(file ? keepReview : null);
    // El foco vuelve a la fila de la que salió, o al historial.
    requestAnimationFrame(() =>
      panes.current?.querySelector<HTMLElement>('[data-sha][tabindex="0"]')?.focus(),
    );
  };

  const repo = useMemo<GitRepo>(
    () => ({
      state,
      running,
      act,
      commitAndPush,
      addWorktree,
      applyPatch: async () => {
        if (await applyPatch()) {
          setPicked(CHANGES);
          setTab('changes');
        }
      },
      ask: setAsk,
      openFile,
      openCommit,
      openRebase,
      openConflict,
      openCompare,
      openReview,
      compareFrom,
      say,
    }),
    [
      state,
      running,
      act,
      commitAndPush,
      addWorktree,
      applyPatch,
      setPicked,
      setTab,
      openFile,
      openCommit,
      openRebase,
      openConflict,
      openCompare,
      openReview,
      compareFrom,
      say,
    ],
  );

  // Con el commit elegido ya fuera de la historia (deshecho, otra rama borrada), se vuelve a los cambios.
  const handled = useRef(done);
  useEffect(() => {
    if (done === handled.current) {
      return;
    }
    handled.current = done;
    setNote(null);
    if (['undoCommit', 'resetTo', 'undo', 'redo'].includes(done?.kind ?? '')) {
      setPicked(CHANGES);
    }
  }, [done, setPicked]);

  const current = picked === CHANGES ? null : picked;

  const editing = overlay?.kind === 'rebase' || overlay?.kind === 'conflict';
  // La revisión ocupa lo mismo que un editor, pero sus teclas siguen siendo las de siempre.
  const whole = editing || overlay?.kind === 'review';
  const showChanges = () => {
    setPicked(CHANGES);
    setTab('changes');
  };

  return (
    <GitContext value={repo}>
      <HighlightContext value={highlight}>
        <div className={styles['root']}>
          <Toolbar onCancel={() => void transport.cancelGit(id).catch(() => undefined)} />
          {(state.operation !== null || state.conflicts.length > 0) && (
            <Suspense>
              <Operation compact={overlay?.kind === 'conflict'} />
            </Suspense>
          )}
          {failure && (
            <Suspense>
              <Problem failure={failure} onClose={dismiss} />
            </Suspense>
          )}
          {broken && <GitError code={broken} />}
          {/* Siempre presente y en la línea del título: se anuncia sin mover nada. */}
          <TitleAside>
            <span className={styles['announce']} role="status">
              {running ? (
                <span>
                  {t(
                    running === 'checkDependencies'
                      ? 'git.busy.check'
                      : running === 'fetch' ||
                          running === 'pull' ||
                          running === 'push' ||
                          running === 'commit'
                        ? `git.busy.${running}`
                        : 'git.busy.generic',
                  )}
                </span>
              ) : note ? (
                <span>{note}</span>
              ) : (
                done && (
                  <>
                    <span>{t(`git.done.${done.kind}`)}</span>
                    {done.unchecked && <span>{t('git.review.unchecked')}</span>}
                    {done.undo.length > 0 && (
                      <Button onClick={() => void bringBack(done.undo)}>
                        {t('git.undoDiscard')}
                      </Button>
                    )}
                  </>
                )
              )}
            </span>
          </TitleAside>
          <div className={styles['tabs']} data-tab={tab}>
            <Tabs
              label={t('git.tabs.label')}
              value={tab}
              options={[
                ['changes', t(current ? 'git.tabs.commit' : 'git.tabs.changes')],
                ['history', t('git.tabs.history')],
                ['refs', t('git.tabs.refs')],
              ]}
              onChange={setTab}
            />
          </div>
          <div
            ref={panes}
            className={styles['panes']}
            data-tab={tab}
            data-editing={whole || undefined}
            onKeyDown={(event) => {
              // Un editor abierto decide él qué hace Escape: puede haber trabajo sin guardar.
              if (
                event.key === 'Escape' &&
                (file || overlay?.kind === 'compare' || overlay?.kind === 'review') &&
                !event.defaultPrevented
              ) {
                event.preventDefault();
                closeFile();
              }
            }}
          >
            <div className={styles['refs']} data-pane="refs">
              <h2 className="visually-hidden">{t('git.refs.title')}</h2>
              <Refs onShow={show} />
            </div>
            <div className={styles['center']}>
              {/* La historia sigue puesta debajo: al volver está donde se dejó. */}
              <div className={styles['history']} hidden={file !== null || overlay !== null}>
                <h2 className="visually-hidden">{t('git.tabs.history')}</h2>
                <History
                  selected={picked}
                  reveal={reveal}
                  comparing={comparing}
                  onStopComparing={stopComparing}
                  onSelect={select}
                />
              </div>
              {file && (
                <Suspense fallback={<Loading />}>
                  <FileView file={file} view={view} onView={setView} onClose={closeFile} />
                </Suspense>
              )}
              {overlay && !(overlay.kind === 'review' && file) && (
                <Suspense fallback={<Loading />}>
                  {overlay.kind === 'compare' ? (
                    <CompareView from={overlay.from} to={overlay.to} onClose={closeFile} />
                  ) : overlay.kind === 'rebase' ? (
                    <RebaseView key={overlay.base} base={overlay.base} onClose={closeFile} />
                  ) : overlay.kind === 'conflict' ? (
                    <ConflictView key={overlay.path} path={overlay.path} onClose={closeFile} />
                  ) : (
                    <ReviewView held={overlay.held} onClose={closeFile} />
                  )}
                </Suspense>
              )}
            </div>
            <div className={styles['side']} data-pane="side">
              {current ? (
                <Suspense fallback={<Loading />}>
                  <CommitPanel
                    key={current}
                    sha={current}
                    selected={file}
                    onBack={() => {
                      setPicked(CHANGES);
                      setFile(null);
                    }}
                  />
                </Suspense>
              ) : (
                <>
                  <h2 className="visually-hidden">{t('git.changes.title')}</h2>
                  <Changes selected={file} />
                </>
              )}
            </div>
            <Suspense>
              <Splitter pane="refs" />
              {!whole && <Splitter pane="side" />}
            </Suspense>
          </div>
        </div>
        <Suspense>
          <Commands editing={editing} onChanges={showChanges} />
        </Suspense>
        <Suspense>
          <BranchDrag area={panes} />
        </Suspense>
        {ask && (
          <Suspense>
            <Dialogs
              ask={ask}
              onAsk={setAsk}
              onClose={() => setAsk(null)}
              act={(action) => void act(action)}
            />
          </Suspense>
        )}
      </HighlightContext>
    </GitContext>
  );
}

export function Workspace({ id, onRemove }: { id: string; onRemove: () => void }) {
  const { t } = useTranslation();
  const heldRef = useRef<((held: Held) => void) | null>(null);
  const onHeld = useCallback((held: Held) => heldRef.current?.(held), []);
  const actions = useActions(id, onHeld);
  const query = useGitState(id, actions.running !== null);
  const outcome = query.data;
  if (outcome?.state) {
    return <Open state={outcome.state} actions={actions} heldRef={heldRef} />;
  }
  return (
    <>
      {query.isError && (
        <GitError code={errorCode(query.error)} onRetry={() => void query.refetch()} />
      )}
      {query.isPending && <Loading />}
      {outcome?.kind === 'failed' && (
        <div className={styles['unavailable']} role="alert">
          <ProblemText failure={outcome} />
          <p>{t('git.repo.gone')}</p>
          <div className={styles['fixes']}>
            <Button onClick={() => void query.refetch()}>{t('git.problem.retry')}</Button>
            <Button onClick={onRemove}>{t('git.repo.remove')}</Button>
          </div>
        </div>
      )}
    </>
  );
}
