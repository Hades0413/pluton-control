/** Los pull requests abiertos de todos los repositorios, ordenados por lo que toca hacer con ellos. */
import { useQuery } from '@tanstack/react-query';
import { useDeferredValue } from 'react';
import { useTranslation } from 'react-i18next';
import { useInterface } from '../../app/remember';
import { useSession, useSessionState } from '../../app/session';
import type { CommitCi } from '../../bindings/CommitCi';
import type { PullItem } from '../../bindings/PullItem';
import type { PullsReport } from '../../bindings/PullsReport';
import { Age } from '../../components/Age';
import { Badge } from '../../components/Badge';
import { Button } from '../../components/Button';
import { Chips } from '../../components/Chips';
import { DisclosureButton } from '../../components/Disclosure';
import { List } from '../../components/List';
import { showIndex } from '../../components/pages';
import { QueryView } from '../../components/QueryView';
import { RepoName } from '../../components/RepoName';
import { RowButton } from '../../components/RowButton';
import { SearchField } from '../../components/SearchField';
import { Select } from '../../components/Select';
import { Empty } from '../../components/States';
import { Toolbar } from '../../components/Toolbar';
import { useTransport } from '../../transport/transport';
import { CI_TONES } from '../graph/CiState';
import { DetailPanel, GonePanel } from '../detail/DetailPanel';
import { useKept } from '../detail/hold';
import { PullDetail } from '../detail/PullDetail';
import { useSelection, type Selection } from '../detail/selection';
import { useOwner } from '../owner/scope';
import {
  entries,
  filterPulls,
  groupOf,
  GROUPS,
  NO_FILTERS,
  pullKey,
  type Entry,
  type GroupKey,
  type PullFilters,
} from './pulls';
import styles from './Pulls.module.css';

const listId = (group: GroupKey) => `pulls.${group}`;
const openKey = (group: GroupKey, name: string) => `pulls.open.${group}.${name}`;

function Ci({ status }: { status: CommitCi }) {
  const { t } = useTranslation();
  return <Badge tone={CI_TONES[status]}>{t(`pulls.ci.${status}`)}</Badge>;
}

function PullRow({ item, selection }: { item: PullItem; selection: Selection }) {
  const { t } = useTranslation();
  const key = pullKey(item);
  const selected = selection.selected === key;
  return (
    <div className={styles['row']} data-clickable="" data-selected={selected ? '' : undefined}>
      <RowButton rowKey={key} selected={selected} onOpen={() => selection.open(key)}>
        <span className={styles['title']}>{item.title}</span>
      </RowButton>
      <span className={styles['where']}>
        <span className={styles['repo']}>
          <RepoName owner={item.repo.owner} name={item.repo.name} /> #{item.number}
        </span>
        <span>
          {item.author.replace(/\[bot\]$/, '')}
          {item.bot && ` (${t('pulls.automatic')})`}
        </span>
      </span>
      <span className={styles['ci']}>
        <Ci status={item.ci} />
      </span>
      <span className={styles['when']}>
        {item.createdAt === null ? (
          <span className={styles['undated']}>{t('pulls.noDate')}</span>
        ) : (
          <>
            <span className="visually-hidden">{t('pulls.opened')} </span>
            <Age at={item.createdAt} />
          </>
        )}
      </span>
    </div>
  );
}

function PackageRow({
  group,
  entry,
  selection,
}: {
  group: GroupKey;
  entry: Extract<Entry, { kind: 'package' }>;
  selection: Selection;
}) {
  const { t } = useTranslation();
  const [open, setOpen] = useSessionState(openKey(group, entry.name), false);
  return (
    <div>
      <DisclosureButton open={open} onClick={() => setOpen(!open)}>
        <strong>{t('pulls.package', { name: entry.name, count: entry.items.length })}</strong>
        <span className={styles['undated']}>{t('pulls.inRepos', { count: entry.repos })}</span>
      </DisclosureButton>
      {open && (
        <ul className={styles['inside']}>
          {entry.items.map((item) => (
            <li key={pullKey(item)}>
              <PullRow item={item} selection={selection} />
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}

function Panel({
  found: listed,
  selection,
}: {
  found: PullItem | undefined;
  selection: Selection;
}) {
  const found = useKept(listed, selection.selected);
  if (selection.selected === null) {
    return null;
  }
  if (!found) {
    return <GonePanel selection={selection} />;
  }
  const name = `${found.repo.owner}/${found.repo.name}`;
  return (
    <DetailPanel
      selection={selection}
      title={found.title}
      context={`${name} #${found.number}`}
      link={{ url: found.url, subject: `${name} #${found.number}`, quiet: true }}
    >
      <PullDetail key={pullKey(found)} item={found} />
    </DetailPanel>
  );
}

function Pulls({ report }: { report: PullsReport }) {
  const { t } = useTranslation();
  const session = useSession();
  const { pageSize } = useInterface();
  const { shows } = useOwner();
  const [filters, setFilters] = useSessionState<PullFilters>('pulls.filters', NO_FILTERS);
  const deferred = useDeferredValue(filters);
  const mine = report.items.filter((item) => shows(item.repo.owner));
  const repos = [
    ...new Map(mine.map(({ repo }) => [repo.id, `${repo.owner}/${repo.name}`] as const)).entries(),
  ].sort((a, b) => a[1].localeCompare(b[1]));
  const repo = repos.some(([id]) => id === deferred.repo) ? deferred.repo : '';
  const found = filterPulls(mine, { ...deferred, repo });
  const groups = GROUPS.map((key) => ({
    key,
    list: entries(found.filter((item) => groupOf(item) === key)),
  })).filter(({ list }) => list.length > 0);
  const order = groups.flatMap(({ list }) =>
    list.flatMap((entry) =>
      entry.kind === 'pull' ? [pullKey(entry.item)] : entry.items.map(pullKey),
    ),
  );
  const selection = useSelection('pulls', order, (key) => {
    for (const { key: group, list } of groups) {
      const index = list.findIndex((entry) =>
        entry.kind === 'pull'
          ? pullKey(entry.item) === key
          : entry.items.some((item) => pullKey(item) === key),
      );
      const entry = list[index];
      if (entry) {
        showIndex(session, listId(group), index, pageSize);
        if (entry.kind === 'package') {
          session.set(openKey(group, entry.name), true);
        }
        return;
      }
    }
  });
  const set = (change: Partial<PullFilters>) => setFilters({ ...filters, ...change });
  const filtering = filters.author !== 'all' || repo !== '' || filters.search !== '';
  const open = report.items.find((item) => pullKey(item) === selection.selected);

  return (
    <div className={styles['pulls']}>
      <p className={styles['intro']}>{t('pulls.intro')}</p>
      {!report.data.complete && <p className={styles['incomplete']}>{t('pulls.incomplete')}</p>}
      {mine.length === 0 ? (
        <Empty glyph="branch">{t('pulls.empty')}</Empty>
      ) : (
        <>
          <Toolbar
            end={
              <p className={styles['total']} role="status">
                {t('pulls.total', { count: found.length })}
              </p>
            }
          >
            <Chips
              label={t('pulls.author')}
              value={filters.author}
              options={(['all', 'people', 'bots'] as const).map((each) => [
                each,
                t(`pulls.${each}`),
                filterPulls(mine, { ...deferred, repo, author: each }).length,
              ])}
              onChange={(author) => set({ author })}
            />
            <SearchField
              hideLabel
              label={t('pulls.search')}
              value={filters.search}
              placeholder={t('pulls.searchHint')}
              onChange={(search) => set({ search })}
            />
            <Select
              hideLabel
              label={t('pulls.repo')}
              value={repo}
              options={[['', t('pulls.allRepos')] as const, ...repos]}
              onChange={(next) => set({ repo: next })}
            />
          </Toolbar>
          {groups.length === 0 && (
            <Empty
              action={
                filtering && (
                  <Button onClick={() => setFilters(NO_FILTERS)}>{t('pulls.clear')}</Button>
                )
              }
            >
              {t('pulls.noMatch')}
            </Empty>
          )}
          {groups.map(({ key, list }) => (
            <section key={key} className={styles['group']} data-group={key}>
              <h2>
                {t(`pulls.group.${key}`)}{' '}
                <span className={styles['groupTotal']}>
                  {list.reduce(
                    (sum, entry) => sum + (entry.kind === 'pull' ? 1 : entry.items.length),
                    0,
                  )}
                </span>
              </h2>
              <p className={styles['hint']}>{t(`pulls.hint.${key}`)}</p>
              <List
                id={listId(key)}
                label={t('pulls.list', { group: t(`pulls.group.${key}`) })}
                items={list}
                itemKey={(entry) =>
                  entry.kind === 'pull' ? pullKey(entry.item) : `package.${entry.name}`
                }
              >
                {(entry) =>
                  entry.kind === 'pull' ? (
                    <PullRow item={entry.item} selection={selection} />
                  ) : (
                    <PackageRow group={key} entry={entry} selection={selection} />
                  )
                }
              </List>
            </section>
          ))}
        </>
      )}
      <Panel found={open} selection={selection} />
    </div>
  );
}

export function PullsPage() {
  const transport = useTransport();
  const query = useQuery({ queryKey: ['core', 'pulls'], queryFn: () => transport.pulls() });
  return <QueryView query={query}>{(report) => <Pulls report={report} />}</QueryView>;
}
