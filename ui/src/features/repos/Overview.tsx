/**
 * La ficha de un repositorio: lo que ya está en la caché (PR abiertos y última CI) y, pedido a GitHub solo al abrirla,
 * de qué va, con qué está hecho, qué se ha tocado y quién contribuye.
 */
import { useQuery } from '@tanstack/react-query';
import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useCi } from '../../app/queries';
import { href } from '../../app/router';
import { useSession } from '../../app/session';
import type { Repo } from '../../bindings/Repo';
import type { RepoOverview } from '../../bindings/RepoOverview';
import type { RepoReport } from '../../bindings/RepoReport';
import { Age } from '../../components/Age';
import { Badge, type Tone } from '../../components/Badge';
import { Button } from '../../components/Button';
import { OpenLink } from '../../components/OpenLink';
import { Available, Empty, ErrorState, Loading } from '../../components/States';
import { workflowName } from '../../format/format';
import { errorCode, useTransport } from '../../transport/transport';
import { ChangesViewer } from '../diff/viewer';
import { commitLoad } from '../graph/useCommit';
import { pullKey } from '../pulls/pulls';
import { openGraph } from '../ci/openGraph';
import { runLabel, runTone } from '../ci/status';
import detail from '../detail/Detail.module.css';
import { Facts, Section } from '../detail/parts';
import styles from './Overview.module.css';

type Health = RepoReport['health'];

/** Cuántos PR se enseñan antes de mandar a su pantalla. */
const PULLS_SHOWN = 5;
/** Quien recorre la lista con las flechas solo pide aquello en lo que se detiene. */
const SETTLE_MS = 150;

const CI_TONES: Record<string, Tone> = {
  passing: 'ok',
  failing: 'danger',
  running: 'running',
  inconclusive: 'neutral',
  noRuns: 'neutral',
};

/** El tamaño que da GitHub, en KiB. */
function size(kb: number, locale: string): string {
  const value = kb * 1024;
  const [unit, scale] =
    value >= 1e9
      ? (['gigabyte', 1e9] as const)
      : value >= 1e6
        ? (['megabyte', 1e6] as const)
        : (['kilobyte', 1e3] as const);
  return new Intl.NumberFormat(locale, { style: 'unit', unit, maximumFractionDigits: 1 }).format(
    value / scale,
  );
}

function Pulls({ repo, health }: { repo: Repo; health: Health }) {
  const { t } = useTranslation();
  const transport = useTransport();
  const session = useSession();
  const { data } = useQuery({
    queryKey: ['core', 'pulls'],
    queryFn: () => transport.pulls(),
  });
  if (!data) {
    return null;
  }
  const items = data.items.filter((item) => item.repo.id === repo.id);
  const known = health.openPullRequests;
  return (
    <Section
      title={t('repoCard.pulls')}
      {...(known.state === 'known' ? { count: items.length } : {})}
    >
      {items.length === 0 ? (
        // Sin haberlos podido leer no se puede decir que no haya.
        <Available value={known}>{() => <p>{t('repoCard.noPulls')}</p>}</Available>
      ) : (
        <>
          <ul className={styles['list']}>
            {items.slice(0, PULLS_SHOWN).map((item) => (
              <li key={item.number}>
                <button
                  type="button"
                  className={styles['row']}
                  onClick={() => {
                    session.set('detail.pulls', pullKey(item));
                    window.location.hash = href('pulls');
                  }}
                >
                  <strong>{item.title}</strong>
                  <code>#{item.number}</code>
                  <span className={styles['meta']}>
                    <Badge tone={CI_TONES[item.ci] ?? 'neutral'}>
                      {t(`detail.pull.ciState.${item.ci}`)}
                    </Badge>
                    {item.draft && <span>{t('repoCard.draft')}</span>}
                    <span>{item.author}</span>
                    {item.createdAt !== null && <Age at={item.createdAt} />}
                  </span>
                </button>
              </li>
            ))}
          </ul>
          <a className={styles['more']} href={href('pulls')}>
            {t('repoCard.allPulls')}
          </a>
        </>
      )}
    </Section>
  );
}

/** La última ejecución de la rama principal que ya se conoce, y el camino al grafo. */
function DefaultBranch({ repo, health }: { repo: Repo; health: Health }) {
  const { t } = useTranslation();
  const session = useSession();
  const last = useCi()
    .data?.runs.map(({ run }) => run)
    .filter(
      (run) =>
        run.repoId === repo.id &&
        run.branch === repo.defaultBranch &&
        !run.event.startsWith('pull_request'),
    )
    .sort((a, b) => (b.startedAt ?? 0) - (a.startedAt ?? 0))[0];
  return (
    <Section title={t('repoCard.ci')}>
      <p>
        <code className={detail['path']}>{repo.defaultBranch}</code>
      </p>
      {last ? (
        <div className={styles['meta']}>
          <Badge tone={runTone(last.status)}>{t(runLabel(last.status))}</Badge>
          <span>{workflowName(last.workflow)}</span>
          {last.startedAt !== null && <Age at={last.startedAt} />}
        </div>
      ) : (
        <Available value={health.defaultBranchCi}>{() => <p>{t('repoCard.noRuns')}</p>}</Available>
      )}
      <div className={detail['action']}>
        <Button onClick={() => openGraph(session, repo.id, null)}>{t('ci.showGraph')}</Button>
      </div>
    </Section>
  );
}

function Languages({
  languages,
  unknown,
}: {
  languages: RepoOverview['languages'];
  unknown: string;
}) {
  const { t, i18n } = useTranslation();
  const percent = new Intl.NumberFormat(i18n.language, {
    style: 'percent',
    maximumFractionDigits: 1,
  });
  if (languages.length === 0) {
    return <p>{unknown}</p>;
  }
  return (
    <>
      {/* La barra repite la lista de debajo: para quien no la ve, sobra. */}
      <svg
        className={styles['bar']}
        viewBox="0 0 100 1"
        preserveAspectRatio="none"
        aria-hidden="true"
        focusable="false"
      >
        {languages.map((language, index) => (
          <rect
            key={language.name}
            className={styles[`tint${index}`]}
            x={languages.slice(0, index).reduce((sum, each) => sum + each.percent, 0)}
            width={language.percent}
            height="1"
          />
        ))}
      </svg>
      <ul className={styles['legend']}>
        {languages.map((language, index) => (
          <li key={language.name}>
            <span className={`${styles['swatch']} ${styles[`tint${index}`]}`} aria-hidden="true" />
            <span>{language.name || t('repoCard.others')}</span>
            <span className={styles['figure']}>{percent.format(language.percent / 100)}</span>
          </li>
        ))}
      </ul>
    </>
  );
}

/** Cada cambio se abre dentro de la aplicación; desde allí se pasa al anterior y al siguiente. */
function Commits({ commits, repoId }: { commits: RepoOverview['recentCommits']; repoId: string }) {
  const { t } = useTranslation();
  const transport = useTransport();
  const session = useSession();
  const [open, setOpen] = useState<string | null>(null);
  return (
    <>
      <ul className={styles['list']}>
        {commits.map((commit) => (
          <li key={commit.sha}>
            <button type="button" className={styles['row']} onClick={() => setOpen(commit.sha)}>
              <strong>{commit.title}</strong>
              <code>{commit.sha.slice(0, 7)}</code>
              <span className={styles['meta']}>
                <span>{commit.author ?? t('repoCard.unknown')}</span>
                <Age at={commit.date} />
              </span>
            </button>
          </li>
        ))}
      </ul>
      <div className={detail['action']}>
        <Button onClick={() => openGraph(session, repoId, null)}>{t('viewer.allInGraph')}</Button>
      </div>
      {open !== null && (
        <ChangesViewer
          load={commitLoad(
            transport,
            repoId,
            open,
            commits.map((commit) => commit.sha),
          )}
          onClose={() => setOpen(null)}
        />
      )}
    </>
  );
}

function Loaded({ overview, repo }: { overview: RepoOverview; repo: Repo }) {
  const { t, i18n } = useTranslation();
  const name = `${repo.owner}/${repo.name}`;
  const { partial, latestRelease: release } = overview;
  // Con algo sin leer no se puede afirmar que no lo haya.
  const none = (key: string) => (partial ? t('repoCard.unknown') : t(key));
  const count = new Intl.NumberFormat(i18n.language);
  return (
    <>
      {partial && <p className={styles['partial']}>{t('repoCard.partial')}</p>}
      <Section title={t('repoCard.about')}>
        <p>{overview.description ?? t('repoCard.noDescription')}</p>
        {overview.topics.length > 0 && (
          <ul className={styles['topics']} aria-label={t('repoCard.topics')}>
            {overview.topics.map((topic) => (
              <li key={topic}>{topic}</li>
            ))}
          </ul>
        )}
        <Facts
          items={[
            [t('repoCard.license'), overview.license ?? none('repoCard.noLicense')],
            [
              t('repoCard.release'),
              release ? (
                <span key="release" className={styles['release']}>
                  <span>
                    <code className={detail['path']}>{release.tag}</code>
                    {release.name && release.name !== release.tag && ` ${release.name}`}
                  </span>
                  <Age at={release.publishedAt} />
                  <span>
                    <OpenLink url={release.url} subject={`${name} ${release.tag}`} />
                  </span>
                </span>
              ) : (
                none('repoCard.noRelease')
              ),
            ],
            [t('filters.visibility'), t(`visibility.${repo.visibility}`)],
            [t('repoCard.size'), size(overview.sizeKb, i18n.language)],
            [t('repoCard.stars'), count.format(overview.stars)],
            [t('repoCard.forks'), count.format(overview.forks)],
            [t('repoCard.watchers'), count.format(overview.watchers)],
            [t('repoCard.created'), <Age key="created" at={overview.createdAt} />],
            [t('repoCard.pushed'), <Age key="pushed" at={overview.pushedAt} />],
          ]}
        />
      </Section>
      <Section title={t('repoCard.languages')}>
        <Languages languages={overview.languages} unknown={none('repoCard.noLanguages')} />
      </Section>
      <Section title={t('repoCard.commits')}>
        {overview.recentCommits.length === 0 ? (
          <p>{none('repoCard.noCommits')}</p>
        ) : (
          <Commits commits={overview.recentCommits} repoId={repo.id} />
        )}
      </Section>
      <Section title={t('repoCard.contributors')}>
        {overview.contributors.length === 0 ? (
          <p>{none('repoCard.noContributors')}</p>
        ) : (
          <ul className={detail['rows']}>
            {overview.contributors.map(({ login, commits }) => (
              <li key={login} className={styles['person']}>
                <span>{login}</span>
                <span className={styles['figure']}>
                  {t('repoCard.contributions', { count: commits })}
                </span>
              </li>
            ))}
          </ul>
        )}
      </Section>
    </>
  );
}

function About({ repo }: { repo: Repo }) {
  const { t } = useTranslation();
  const transport = useTransport();
  const query = useQuery({
    queryKey: ['detail', 'overview', repo.id],
    queryFn: async ({ signal }) => {
      await new Promise((resolve) => setTimeout(resolve, SETTLE_MS));
      signal.throwIfAborted();
      return transport.repoOverview(repo.id);
    },
    staleTime: 60_000,
    gcTime: 60_000,
  });
  if (query.isError) {
    const code = errorCode(query.error);
    return (
      <Section title={t('repoCard.about')}>
        {code === 'notFound' || code === 'sourceUnavailable' ? (
          <Empty>{t('detail.notFound')}</Empty>
        ) : (
          <ErrorState code={code} onRetry={() => void query.refetch()} />
        )}
      </Section>
    );
  }
  return query.data ? (
    <Loaded overview={query.data} repo={repo} />
  ) : (
    <Section title={t('repoCard.about')}>
      <Loading />
    </Section>
  );
}

export function Overview({ report: { repo, health } }: { report: RepoReport }) {
  return (
    <>
      <Pulls repo={repo} health={health} />
      <DefaultBranch repo={repo} health={health} />
      <About repo={repo} />
    </>
  );
}
