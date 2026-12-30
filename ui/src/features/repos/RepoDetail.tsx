import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useToday } from '../../app/queries';
import { useSession } from '../../app/session';
import type { InboxItem } from '../../bindings/InboxItem';
import type { RepoReport } from '../../bindings/RepoReport';
import { Age } from '../../components/Age';
import type { Tone } from '../../components/Badge';
import { Button } from '../../components/Button';
import { OpenLink } from '../../components/OpenLink';
import { List } from '../../components/List';
import { Available } from '../../components/States';
import { DetailPanel, GonePanel } from '../detail/DetailPanel';
import { openGraph } from '../ci/openGraph';
import { ItemDetail } from '../detail/ItemDetail';
import { Facts, Section, Status } from '../detail/parts';
import detail from '../detail/Detail.module.css';
import type { Selection } from '../detail/selection';
import { ScopeRules } from '../rules/ScopeRules';
import { ItemDate } from '../today/ItemDate';
import { itemKey, useItemText } from '../today/sections';
import { SEVERITIES } from './RepoRow';
import { repoVerdict, type Level } from './verdict';
import styles from './Repos.module.css';

const TONES: Record<Level, Tone> = {
  critical: 'danger',
  broken: 'danger',
  high: 'warning',
  unwatched: 'warning',
  unknown: 'neutral',
  low: 'neutral',
  ok: 'ok',
};

function Pending({ item, onOpen }: { item: InboxItem; onOpen: () => void }) {
  const text = useItemText(item);
  return (
    <>
      <Button onClick={onOpen}>
        {item.kind === 'leakedSecret' || item.kind === 'dependencyAlert'
          ? `#${item.number} ${text}`
          : text}
      </Button>
      <ItemDate item={item} />
    </>
  );
}

function Content({ report }: { report: RepoReport }) {
  const { t } = useTranslation();
  const { repo, health } = report;
  const today = useToday().data;
  const session = useSession();
  // Lo suyo de «Hoy», que se puede abrir aquí mismo.
  const items = (today?.items ?? []).filter((item) => 'repo' in item && item.repo.id === repo.id);
  const [open, setOpen] = useState<string | null>(null);
  const item = items.find((each) => itemKey(each) === open);

  if (item) {
    return (
      <>
        <div className={detail['action']}>
          <Button onClick={() => setOpen(null)}>{t('detail.repo.back')}</Button>
        </div>
        <ItemDetail item={item} />
      </>
    );
  }
  const { level, reasons } = repoVerdict(report);
  return (
    <>
      <Status
        tone={TONES[level]}
        title={t(`verdict.level.${level}`)}
        figures={[
          [
            t('repos.dependabot'),
            <Available key="alerts" value={health.dependabot}>
              {(counts) =>
                SEVERITIES.filter((severity) => counts[severity] > 0)
                  .map((severity) => `${t(`repos.severity.${severity}`)} ${counts[severity]}`)
                  .join(', ') || t('detail.repo.noAlerts')
              }
            </Available>,
          ],
          [
            t('repos.secrets'),
            <Available key="secrets" value={health.secrets}>
              {(count) => count}
            </Available>,
          ],
          [
            t('repos.pullRequests'),
            <Available key="pulls" value={health.openPullRequests}>
              {(count) => count}
            </Available>,
          ],
          [
            t('repos.ci'),
            <Available key="ci" value={health.defaultBranchCi}>
              {(status) => t(`ciStatus.${status}`)}
            </Available>,
          ],
        ]}
      />
      <Section title={t('detail.repo.happening')}>
        {reasons.length === 0 ? (
          <p>{t('detail.repo.fine')}</p>
        ) : (
          <ul className={detail['rows']}>
            {reasons.map(({ key, count }) => (
              <li key={key} className={detail['reason']}>
                <strong>{t(`verdict.reason.${key}`, { count })}</strong>
                <span>{t(`verdict.why.${key}`)}</span>
              </li>
            ))}
          </ul>
        )}
        {health.secrets.state === 'unavailable' && !repo.archived && (
          <p>{t('detail.repo.secretsUnavailable')}</p>
        )}
        {health.dependabot.state === 'unavailable' && !repo.archived && repo.url !== null && (
          <div>
            <OpenLink
              url={`${repo.url}/settings/security_analysis`}
              label={t('detail.repo.enable')}
              subject={`${repo.owner}/${repo.name}`}
            />
          </div>
        )}
      </Section>
      <Section title={t('detail.repo.pending')}>
        {items.length === 0 ? (
          <p>{t('detail.repo.nothing')}</p>
        ) : (
          <List
            id={`repo.${repo.id}`}
            label={t('detail.repo.pending')}
            items={items}
            itemKey={itemKey}
            bare
          >
            {(each) => (
              <div className={styles['pending']}>
                <Pending item={each} onOpen={() => setOpen(itemKey(each))} />
              </div>
            )}
          </List>
        )}
      </Section>
      <div className={detail['action']}>
        <Button onClick={() => openGraph(session, repo.id, null)}>{t('ci.showGraph')}</Button>
      </div>
      <Section title={t('rules.local')}>
        <ScopeRules target={{ owner: repo.owner, repo: repo.name }} />
      </Section>
      <Section title={t('detail.technical')}>
        <Facts
          items={[
            [t('filters.visibility'), t(`visibility.${repo.visibility}`)],
            [
              t('detail.repo.branch'),
              <code key="branch" className={detail['path']}>
                {repo.defaultBranch}
              </code>,
            ],
            [t('detail.repo.activity'), <Age key="age" at={repo.lastActivity} variant="full" />],
          ]}
        />
      </Section>
    </>
  );
}

export function RepoDetail({
  report,
  selection,
}: {
  report: RepoReport | undefined;
  selection: Selection;
}) {
  if (!report) {
    return <GonePanel selection={selection} />;
  }
  const { repo } = report;
  const name = `${repo.owner}/${repo.name}`;
  return (
    <DetailPanel
      selection={selection}
      title={name}
      link={repo.url === null ? null : { url: repo.url, subject: name }}
    >
      <Content key={repo.id} report={report} />
    </DetailPanel>
  );
}
