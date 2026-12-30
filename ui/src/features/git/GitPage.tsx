/** «Git local»: los repositorios de este equipo. Uno abierto, todos en una tabla, o cómo empezar. */
import { lazy, Suspense, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useSessionState } from '../../app/session';
import type { LocalRepo } from '../../bindings/LocalRepo';
import { Button } from '../../components/Button';
import { Glyph } from '../../components/Icon';
import { QueryView } from '../../components/QueryView';
import { Select } from '../../components/Select';
import { errorCode, useTransport, type TransportErrorCode } from '../../transport/transport';
import { GitError } from './Problem';
import { useAddRepos } from './AddRepos';
import { GitIcon } from './GitIcon';
import styles from './GitPage.module.css';
import { Menu } from './Menu';
import { REPO_KEY, useLocalRepos, useStoreRepos } from './queries';
import { TitleAside } from './TitleAside';
import { Workspace } from './Workspace';

const AllRepos = lazy(async () => ({ default: (await import('./AllRepos')).AllRepos }));

function useOptionText() {
  const { t } = useTranslation();
  return (repo: LocalRepo) => {
    if (repo.problem) {
      return t('git.repo.option', {
        name: repo.name,
        detail: t(`git.repo.problem.${repo.problem}`),
      });
    }
    const detail = [
      repo.branch ?? t('git.repo.noBranch'),
      repo.changed > 0 ? t('git.repo.changes', { count: repo.changed }) : t('git.repo.clean'),
      ...(repo.ahead > 0 ? [`↑${repo.ahead}`] : []),
      ...(repo.behind > 0 ? [`↓${repo.behind}`] : []),
    ].join(', ');
    return t('git.repo.option', { name: repo.name, detail });
  };
}

function Repos({ repos }: { repos: readonly LocalRepo[] }) {
  const { t } = useTranslation();
  const transport = useTransport();
  const store = useStoreRepos();
  const [stored, setSelected] = useSessionState<string | null>(REPO_KEY, null);
  const [broken, setBroken] = useState<TransportErrorCode | null>(null);
  const add = useAddRepos(setSelected);
  const text = useOptionText();
  // Con uno solo no hay nada que elegir; si el recordado ya no está, la tabla.
  const only = repos.length === 1 ? repos[0]!.id : '';
  const wanted = stored ?? only;
  const selected = repos.some((repo) => repo.id === wanted) ? wanted : '';

  const remove = (id: string) => {
    setBroken(null);
    transport.removeLocalRepo(id).then(
      (next) => {
        store(next);
        setSelected('');
      },
      (error: unknown) => setBroken(errorCode(error)),
    );
  };

  if (repos.length === 0) {
    return (
      <>
        <section className={styles['intro']}>
          <Glyph name="branch" large />
          <h2>{t('git.empty.title')}</h2>
          <p>{t('git.empty.about')}</p>
          <div className={styles['introActions']}>
            <Button variant="primary" onClick={add.find}>
              {t('git.repo.find')}
            </Button>
            <Button onClick={add.clone}>{t('git.repo.clone')}</Button>
          </div>
          <p className={styles['muted']}>{t('git.empty.safe')}</p>
        </section>
        {add.dialogs}
      </>
    );
  }

  const picker = (
    <div className={styles['picker']}>
      <Select
        label={t('git.repo.label')}
        hideLabel
        value={selected}
        options={[['', t('git.repo.all')], ...repos.map((repo) => [repo.id, text(repo)] as const)]}
        onChange={setSelected}
      />
      <Menu
        label={t('git.repo.add')}
        items={[
          { label: t('git.repo.find'), run: add.find },
          { label: t('git.repo.clone'), run: add.clone },
          ...(selected
            ? [{ label: t('git.repo.remove'), danger: true, run: () => remove(selected) }]
            : []),
        ]}
      >
        <GitIcon name="plus" />
      </Menu>
    </div>
  );

  return (
    <>
      <TitleAside>{picker}</TitleAside>
      {broken && <GitError code={broken} />}
      {selected ? (
        <Workspace key={selected} id={selected} onRemove={() => remove(selected)} />
      ) : (
        <Suspense>
          <AllRepos repos={repos} onOpen={setSelected} onRemove={remove} />
        </Suspense>
      )}
      {add.dialogs}
    </>
  );
}

export function GitPage() {
  const { t } = useTranslation();
  return (
    <QueryView query={useLocalRepos()}>
      {({ gitVersion, repos }) =>
        gitVersion === null ? (
          <p className={styles['intro']}>{t('git.empty.noGit')}</p>
        ) : (
          <Repos repos={repos} />
        )
      }
    </QueryView>
  );
}
