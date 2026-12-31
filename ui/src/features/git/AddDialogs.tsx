/** Los diálogos de añadir: buscar en el equipo, clonar de GitHub y crear uno vacío. Llegan al abrirlos. */
import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useRepos } from '../../app/queries';
import type { GitProblem } from '../../bindings/GitProblem';
import { Button } from '../../components/Button';
import { Checkbox } from '../../components/Checkbox';
import { Dialog, DialogActions } from '../../components/Dialog';
import { Field } from '../../components/Field';
import { SearchField } from '../../components/SearchField';
import { Select } from '../../components/Select';
import { Loading } from '../../components/States';
import { fold } from '../../format/text';
import { errorCode, useTransport, type TransportErrorCode } from '../../transport/transport';
import { ActionButton } from './Action';
import styles from './GitPage.module.css';
import { GitError, ProblemText } from './Problem';
import { useStoreRepos } from './queries';
import type { Finder } from './AddRepos';

const SHOWN = 50;

export function Found({ onClose, onFind }: { onClose: () => void; onFind: Finder }) {
  const { t } = useTranslation();
  const transport = useTransport();
  const store = useStoreRepos();
  const { step, set, search } = onFind;
  const [adding, setAdding] = useState(false);
  if (!step) {
    return null;
  }
  const found = step.kind === 'found' ? step.found : null;
  const chosen = step.kind === 'found' ? step.chosen : new Set<string>();
  const pending = found?.repos.filter((repo) => !repo.added) ?? [];
  const choose = (next: ReadonlySet<string>) => {
    if (step.kind === 'found') {
      set({ ...step, chosen: next });
    }
  };
  return (
    <Dialog title={t('git.find.title')} onClose={onClose}>
      <p className={styles['muted']}>{t('git.find.about')}</p>
      {step.kind === 'searching' && <p role="status">{t('git.find.searching')}</p>}
      {step.kind === 'broken' && <GitError code={step.code} />}
      {found && (
        <>
          {found.repos.length === 0 && <p role="status">{t('git.find.none')}</p>}
          {pending.length > 1 && (
            <Checkbox
              label={t('git.find.all')}
              checked={chosen.size === pending.length}
              onChange={(all) => choose(new Set(all ? pending.map((repo) => repo.id) : []))}
            />
          )}
          <ul className={styles['found']}>
            {found.repos.map((repo) => (
              <li key={repo.id}>
                <Checkbox
                  label={
                    <span className={styles['choice']}>
                      <span>{repo.name}</span>
                      <span className={styles['muted']}>
                        {repo.added ? t('git.find.added') : repo.folder}
                      </span>
                    </span>
                  }
                  checked={repo.added || chosen.has(repo.id)}
                  disabled={repo.added}
                  onChange={(on) => {
                    const next = new Set(chosen);
                    if (on) {
                      next.add(repo.id);
                    } else {
                      next.delete(repo.id);
                    }
                    choose(next);
                  }}
                />
              </li>
            ))}
          </ul>
          {found.truncated && <p className={styles['muted']}>{t('git.find.truncated')}</p>}
        </>
      )}
      <DialogActions>
        <Button onClick={onClose}>{t('git.find.cancel')}</Button>
        {step.kind !== 'searching' && <Button onClick={search}>{t('git.find.again')}</Button>}
        {pending.length > 0 && (
          <ActionButton
            variant="primary"
            blocked={chosen.size === 0}
            busy={adding}
            onClick={() => {
              setAdding(true);
              transport.addLocalRepos([...chosen]).then(
                (repos) => {
                  store(repos);
                  onClose();
                },
                (error: unknown) => {
                  setAdding(false);
                  set({ kind: 'broken', code: errorCode(error) });
                },
              );
            }}
          >
            {chosen.size === 0 ? t('git.find.addNone') : t('git.find.add', { count: chosen.size })}
          </ActionButton>
        )}
      </DialogActions>
    </Dialog>
  );
}

export function Clone({
  onClose,
  onCloned,
}: {
  onClose: () => void;
  onCloned: (id: string) => void;
}) {
  const { t } = useTranslation();
  const transport = useTransport();
  const store = useStoreRepos();
  const repos = useRepos();
  const [query, setQuery] = useState('');
  const [chosen, setChosen] = useState('');
  const [how, setHow] = useState<'ssh' | 'https'>('ssh');
  const [busy, setBusy] = useState(false);
  const [failure, setFailure] = useState<{ problem: GitProblem; output: string | null } | null>(
    null,
  );
  const [broken, setBroken] = useState<TransportErrorCode | null>(null);
  const wanted = fold(query.trim());
  const found = (repos.data?.repos ?? [])
    .map(({ repo }) => ({ id: repo.id, name: `${repo.owner}/${repo.name}` }))
    .filter((repo) => fold(repo.name).includes(wanted));

  const clone = async () => {
    setBusy(true);
    setFailure(null);
    setBroken(null);
    try {
      const outcome = await transport.cloneRepo(chosen, how === 'ssh');
      if (outcome.kind === 'done') {
        store(await transport.localRepos());
        onCloned(outcome.repo.id);
      } else if (outcome.kind === 'failed' && outcome.problem !== 'cancelled') {
        setFailure(outcome);
      }
    } catch (error) {
      setBroken(errorCode(error));
    }
    setBusy(false);
  };

  // Aún no hay id local: el clonado se cancela por el del repositorio en GitHub.
  const close = () => {
    if (busy) {
      void transport.cancelGit(chosen).catch(() => undefined);
    }
    onClose();
  };

  return (
    <Dialog title={t('git.clone.title')} onClose={close}>
      <p className={styles['muted']}>{t('git.clone.about')}</p>
      <SearchField label={t('git.clone.search')} value={query} onChange={setQuery} />
      {repos.isPending && <Loading />}
      {repos.data && found.length === 0 && <p role="status">{t('git.clone.none')}</p>}
      {found.length > 0 && (
        <fieldset className={styles['repos']} disabled={busy}>
          <legend className="visually-hidden">{t('git.clone.list')}</legend>
          {found.slice(0, SHOWN).map((repo) => (
            <label key={repo.id}>
              <input
                type="radio"
                name="clone-repo"
                checked={chosen === repo.id}
                onChange={() => setChosen(repo.id)}
              />
              {repo.name}
            </label>
          ))}
        </fieldset>
      )}
      {found.length > SHOWN && (
        <p className={styles['muted']}>
          {t('git.clone.more', { shown: SHOWN, total: found.length })}
        </p>
      )}
      <Select
        label={t('git.clone.how')}
        value={how}
        options={[
          ['ssh', t('git.clone.ssh')],
          ['https', t('git.clone.https')],
        ]}
        onChange={setHow}
      />
      {failure && (
        <div role="alert" className={styles['failure']}>
          <ProblemText failure={failure} />
        </div>
      )}
      {broken && <GitError code={broken} />}
      <DialogActions>
        <Button onClick={close}>{t(busy ? 'git.clone.stop' : 'git.find.cancel')}</Button>
        <ActionButton
          variant="primary"
          blocked={chosen === ''}
          busy={busy}
          onClick={() => void clone()}
        >
          {t(busy ? 'git.clone.busy' : 'git.clone.go')}
        </ActionButton>
      </DialogActions>
    </Dialog>
  );
}

export function Create({
  onClose,
  onCreated,
}: {
  onClose: () => void;
  onCreated: (id: string) => void;
}) {
  const { t } = useTranslation();
  const transport = useTransport();
  const store = useStoreRepos();
  const [name, setName] = useState('');
  const [busy, setBusy] = useState(false);
  const [failure, setFailure] = useState<{ problem: GitProblem; output: string | null } | null>(
    null,
  );
  const [broken, setBroken] = useState<TransportErrorCode | null>(null);
  const create = async () => {
    setBusy(true);
    setFailure(null);
    setBroken(null);
    try {
      const outcome = await transport.createLocalRepo(name.trim());
      if (outcome.kind === 'done') {
        store(await transport.localRepos());
        onCreated(outcome.repo.id);
        return;
      }
      if (outcome.kind === 'failed' && outcome.problem !== 'cancelled') {
        setFailure(outcome);
      }
    } catch (error) {
      setBroken(errorCode(error));
    }
    setBusy(false);
  };
  // Los dos motivos propios de aquí se dicen con sus palabras.
  const own = failure?.problem === 'notPossible' || failure?.problem === 'invalid';
  return (
    <Dialog title={t('git.create.title')} onClose={onClose}>
      <form
        className={styles['form']}
        onSubmit={(event) => {
          event.preventDefault();
          if (name.trim() && !busy) {
            void create();
          }
        }}
      >
        <p className={styles['muted']}>{t('git.create.about')}</p>
        <Field
          label={t('git.create.name')}
          value={name}
          data-autofocus=""
          autoComplete="off"
          spellCheck={false}
          onChange={(event) => setName(event.target.value)}
        />
        {failure && (
          <div role="alert" className={styles['failure']}>
            {own ? (
              <p>{t(`git.create.${failure.problem as 'notPossible' | 'invalid'}`)}</p>
            ) : (
              <ProblemText failure={failure} />
            )}
          </div>
        )}
        {broken && <GitError code={broken} />}
        <DialogActions>
          <Button onClick={onClose}>{t('git.confirm.cancel')}</Button>
          <Button type="submit" variant="primary" disabled={!name.trim() || busy}>
            {t('git.create.go')}
          </Button>
        </DialogActions>
      </form>
    </Dialog>
  );
}
