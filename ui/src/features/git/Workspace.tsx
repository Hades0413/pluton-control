/**
 * Un repositorio abierto: acciones arriba, avisos, y tres zonas (ramas, historial o archivo, y cambios o commit). Si no
 * caben las tres, se ven por pestañas. Aquí se actúa: una sola acción a la vez, y lo que devuelve es el estado nuevo.
 */
import { useQueryClient } from '@tanstack/react-query';
import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useSession, useSessionState } from '../../app/session';
import type { GitAction } from '../../bindings/GitAction';
import type { GitState } from '../../bindings/GitState';
import { Button } from '../../components/Button';
import { Loading } from '../../components/States';
import { Tabs } from '../../components/Tabs';
import { errorCode, useTransport, type TransportErrorCode } from '../../transport/transport';
import { Changes, draftKey } from './Changes';
import { CommitPanel } from './CommitPanel';
import { GitContext, type FileChoice, type FileView as View, type GitRepo } from './context';
import { Dialogs, type Ask } from './Dialogs';
import { FileView } from './FileView';
import { CHANGES, History, type Reveal } from './History';
import { Operation } from './Operation';
import { GitError, Problem, ProblemText } from './Problem';
import type { Failure } from './problems';
import { known, useGitState, useStoreState } from './queries';
import { Refs } from './Refs';
import { TitleAside } from './TitleAside';
import { Toolbar } from './Toolbar';
import { useFill } from './useFill';
import styles from './Workspace.module.css';

type Tab = 'changes' | 'history' | 'refs';

interface Done {
  kind: GitAction['kind'];
  /** Las copias de lo descartado (una de lo cambiado y otra de lo nuevo), para recuperarlo. */
  undo: readonly string[];
}

function useActions(id: string) {
  const transport = useTransport();
  const client = useQueryClient();
  const session = useSession();
  const [running, setRunning] = useState<GitAction['kind'] | null>(null);
  const [failure, setFailure] = useState<Failure | null>(null);
  const [broken, setBroken] = useState<TransportErrorCode | null>(null);
  const [done, setDone] = useState<Done | null>(null);
  const busy = useRef(false);
  const store = useStoreState(id);

  const act = useCallback(
    async (action: GitAction): Promise<boolean> => {
      if (busy.current) {
        return false;
      }
      busy.current = true;
      setRunning(action.kind);
      setFailure(null);
      setBroken(null);
      setDone(null);
      try {
        const before = new Set(known(client, id)?.stashes.map(({ sha }) => sha));
        const outcome = await transport.gitAct(id, action);
        await store(outcome);
        void client.invalidateQueries({ queryKey: ['git', 'diff', id] });
        void client.invalidateQueries({ queryKey: ['git', 'blame', id] });
        if (outcome.kind === 'failed') {
          setFailure({ problem: outcome.problem, output: outcome.output, action });
          return false;
        }
        if (action.kind === 'commit') {
          session.forget(draftKey(id));
        }
        const copies = outcome.state.stashes.filter(
          ({ sha, backup }) => backup && !before.has(sha),
        );
        setDone({
          kind: action.kind,
          undo: action.kind === 'discard' ? copies.map(({ sha }) => sha) : [],
        });
        return true;
      } catch (error) {
        setBroken(errorCode(error));
        return false;
      } finally {
        busy.current = false;
        setRunning(null);
      }
    },
    [transport, client, session, store, id],
  );

  const dismiss = useCallback(() => {
    setFailure(null);
    setBroken(null);
  }, []);

  return { running, failure, broken, done, act, dismiss };
}

function Open({ state, actions }: { state: GitState; actions: ReturnType<typeof useActions> }) {
  const { t } = useTranslation();
  const transport = useTransport();
  const { id } = state.repo;
  const { running, failure, broken, done, act, dismiss } = actions;
  const [picked, setPicked] = useSessionState<string>(`git.picked.${id}`, CHANGES);
  const [tab, setTab] = useSessionState<Tab>('git.tab', 'changes');
  const [file, setFile] = useState<FileChoice | null>(null);
  const [view, setView] = useState<View>('diff');
  const [ask, setAsk] = useState<Ask | null>(null);
  const [reveal, setReveal] = useState<Reveal | null>(null);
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
      setReveal({ sha });
      setTab('changes');
    },
    [setPicked, setTab],
  );
  const show = useCallback(
    (sha: string) => {
      setPicked(sha);
      setFile(null);
      setReveal({ sha });
      setTab('history');
    },
    [setPicked, setTab],
  );
  const select = useCallback(
    (sha: string) => {
      setPicked(sha);
      setTab('changes');
    },
    [setPicked, setTab],
  );
  const closeFile = () => {
    setFile(null);
    // El foco vuelve a la fila de la que salió, o al historial.
    requestAnimationFrame(() =>
      panes.current?.querySelector<HTMLElement>('[data-sha][tabindex="0"]')?.focus(),
    );
  };

  const repo = useMemo<GitRepo>(
    () => ({ state, running, act, ask: setAsk, openFile, openCommit }),
    [state, running, act, openFile, openCommit],
  );

  // Con el commit elegido ya fuera de la historia (deshecho, otra rama borrada), se vuelve a los cambios.
  const handled = useRef(done);
  useEffect(() => {
    if (done === handled.current) {
      return;
    }
    handled.current = done;
    if (done?.kind === 'undoCommit' || done?.kind === 'resetTo') {
      setPicked(CHANGES);
    }
  }, [done, setPicked]);

  const current = picked === CHANGES ? null : picked;

  return (
    <GitContext value={repo}>
      <div className={styles['root']}>
        <Toolbar onCancel={() => void transport.cancelGit(id).catch(() => undefined)} />
        <Operation />
        {failure && <Problem failure={failure} onClose={dismiss} />}
        {broken && <GitError code={broken} />}
        {/* Siempre presente y en la línea del título: se anuncia sin mover nada. */}
        <TitleAside>
          <span className={styles['announce']} role="status">
            {running ? (
              <span>
                {t(
                  running === 'fetch' ||
                    running === 'pull' ||
                    running === 'push' ||
                    running === 'commit'
                    ? `git.busy.${running}`
                    : 'git.busy.generic',
                )}
              </span>
            ) : (
              done && (
                <>
                  <span>{t(`git.done.${done.kind}`)}</span>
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
          onKeyDown={(event) => {
            if (event.key === 'Escape' && file && !event.defaultPrevented) {
              event.preventDefault();
              closeFile();
            }
          }}
        >
          <div className={styles['refs']}>
            <h2 className="visually-hidden">{t('git.refs.title')}</h2>
            <Refs onShow={show} />
          </div>
          <div className={styles['center']}>
            {/* La historia sigue puesta debajo: al volver está donde se dejó. */}
            <div className={styles['history']} hidden={file !== null}>
              <h2 className="visually-hidden">{t('git.tabs.history')}</h2>
              <History selected={picked} reveal={reveal} onSelect={select} />
            </div>
            {file && <FileView file={file} view={view} onView={setView} onClose={closeFile} />}
          </div>
          <div className={styles['side']}>
            {current ? (
              <CommitPanel
                key={current}
                sha={current}
                selected={file}
                onBack={() => {
                  setPicked(CHANGES);
                  setFile(null);
                }}
              />
            ) : (
              <>
                <h2 className="visually-hidden">{t('git.changes.title')}</h2>
                <Changes selected={file} />
              </>
            )}
          </div>
        </div>
      </div>
      <Dialogs ask={ask} onClose={() => setAsk(null)} act={(action) => void act(action)} />
    </GitContext>
  );
}

export function Workspace({ id, onRemove }: { id: string; onRemove: () => void }) {
  const { t } = useTranslation();
  const actions = useActions(id);
  const query = useGitState(id, actions.running !== null);
  const outcome = query.data;
  if (outcome?.state) {
    return <Open state={outcome.state} actions={actions} />;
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
