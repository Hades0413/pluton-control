/** Ejecuciones agrupadas por repositorio: el nombre una vez y debajo una línea por flujo. */
import type { ReactNode } from 'react';
import { useTranslation } from 'react-i18next';
import { useSessionState } from '../../app/session';
import type { CiRun } from '../../bindings/CiRun';
import { DisclosureButton } from '../../components/Disclosure';
import { List } from '../../components/List';
import { RepoName } from '../../components/RepoName';
import { parseUpdate } from './jargon';
import type { RepoRuns } from './groups';
import styles from './Run.module.css';

/** Con más, se pliega para que un repositorio no ocupe la pantalla. */
const OPEN_UP_TO = 4;
const NAMED = 4;

export const openKey = (list: string, repoId: string) => `ci.open.${list}.${repoId}`;

function Group({
  list,
  group,
  collapsed,
  row,
}: {
  list: string;
  group: RepoRuns;
  /** Plegado de partida aunque sean pocas. */
  collapsed: boolean;
  row: (item: CiRun, grouped: boolean) => ReactNode;
}) {
  const { t } = useTranslation();
  const { repo, runs } = group;
  const [open, setOpen] = useSessionState(
    openKey(list, repo.id),
    !collapsed && runs.length <= OPEN_UP_TO,
  );
  const name = `${repo.owner}/${repo.name}`;
  // Qué se intentaba actualizar, para decidir sin abrir.
  const packages = [
    ...new Set(runs.flatMap(({ run }) => parseUpdate(run.workflow)?.packages ?? [])),
  ];
  // Un solo flujo no necesita grupo: repositorio y flujo en una línea.
  const [only] = runs;
  if (runs.length === 1 && only) {
    return <>{row(only, false)}</>;
  }
  const checks = runs.filter(({ run }) => parseUpdate(run.workflow) === null).length;
  return (
    <>
      <DisclosureButton open={open} onClick={() => setOpen(!open)}>
        <span className={styles['title']}>
          <RepoName owner={repo.owner} name={repo.name} />
        </span>
        <span className={styles['muted']}>
          {list === 'dependabot'
            ? [
                runs.length - checks > 0 &&
                  t('ci.tally.dependabot', { count: runs.length - checks }),
                // Propuso la actualización y lo que falla son las comprobaciones de su PR.
                checks > 0 && t('ci.tally.checks', { count: checks }),
              ]
                .filter(Boolean)
                .join(', ')
            : t(`ci.tally.${list}`, { count: runs.length })}
        </span>
        {list === 'dependabot' && packages.length > 0 && (
          <span className={styles['muted']}>
            {packages.slice(0, NAMED).join(', ')}
            {packages.length > NAMED && ` ${t('plan.more', { count: packages.length - NAMED })}`}
          </span>
        )}
      </DisclosureButton>
      {open && (
        <div className={styles['lines']}>
          <List
            id={`ci.${list}.${repo.id}`}
            label={t('ci.ofRepo', { repo: name })}
            items={runs}
            itemKey={({ run }) => run.id}
            bare
          >
            {(item) => row(item, true)}
          </List>
        </div>
      )}
    </>
  );
}

export function RepoRunGroups({
  list,
  label,
  groups,
  collapsed = false,
  row,
}: {
  list: 'failing' | 'dependabot' | 'rest';
  label: string;
  groups: readonly RepoRuns[];
  collapsed?: boolean;
  row: (item: CiRun, grouped: boolean) => ReactNode;
}) {
  return (
    <List id={`ci.${list}`} label={label} items={groups} itemKey={({ repo }) => repo.id}>
      {(group) => <Group list={list} group={group} collapsed={collapsed} row={row} />}
    </List>
  );
}
