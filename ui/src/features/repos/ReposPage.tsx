import { useTranslation } from 'react-i18next';
import { useRepos } from '../../app/queries';
import type { AlertCounts } from '../../bindings/AlertCounts';
import type { CiStatus } from '../../bindings/CiStatus';
import type { RepoReport } from '../../bindings/RepoReport';
import { Age } from '../../components/Age';
import { Badge, type Tone } from '../../components/Badge';
import { List } from '../../components/List';
import { QueryView } from '../../components/QueryView';
import { Row } from '../../components/Row';
import styles from '../../components/Row.module.css';
import { Available, DataNotice, Empty } from '../../components/States';

const CI_TONES: Record<CiStatus, Tone> = { passing: 'ok', broken: 'danger', noRuns: 'neutral' };

function alertTone({ critical, high, medium, low }: AlertCounts): Tone {
  if (critical > 0) {
    return 'danger';
  }
  return high + medium + low > 0 ? 'warning' : 'ok';
}

/** La fecha más antigua entre los datos de la fila. */
function oldest({ health }: RepoReport): number | null {
  const dates = Object.values(health.updated).filter((at): at is number => at !== null);
  return dates.length > 0 ? Math.min(...dates) : null;
}

function RepoRow({ report }: { report: RepoReport }) {
  const { t } = useTranslation();
  const { repo, health } = report;
  return (
    <Row
      aside={
        <>
          <span>
            {t('repos.ci')}{' '}
            <Available value={health.defaultBranchCi}>
              {(status) => <Badge tone={CI_TONES[status]}>{t(`ciStatus.${status}`)}</Badge>}
            </Available>
          </span>
          <span>
            {t('repos.dependabot')}{' '}
            <Available value={health.dependabot}>
              {(counts) => (
                <Badge tone={alertTone(counts)}>{t('repos.alertCounts', { ...counts })}</Badge>
              )}
            </Available>
          </span>
          <span>
            {t('repos.secrets')}{' '}
            <Available value={health.secrets}>
              {(count) => <Badge tone={count > 0 ? 'danger' : 'ok'}>{count}</Badge>}
            </Available>
          </span>
          <span>
            {t('repos.pullRequests')}{' '}
            <Available value={health.openPullRequests}>
              {(count) => <Badge tone="neutral">{count}</Badge>}
            </Available>
          </span>
          <Age at={oldest(report)} />
        </>
      }
    >
      <span>
        {repo.owner}/{repo.name}
      </span>
      <span className={styles['muted']}>
        {[t(`visibility.${repo.visibility}`), ...repo.labels.map((label) => t(`label.${label}`))]
          .concat(repo.archived ? [t('repos.archived')] : [])
          .join(' · ')}
      </span>
    </Row>
  );
}

export function ReposPage() {
  const { t } = useTranslation();
  return (
    <QueryView query={useRepos()}>
      {({ repos, data }) => (
        <>
          <DataNotice data={data} />
          {repos.length === 0 ? (
            <Empty>{t('repos.empty')}</Empty>
          ) : (
            <List label={t('nav.repos')} items={repos} itemKey={({ repo }) => repo.id}>
              {(report) => <RepoRow report={report} />}
            </List>
          )}
        </>
      )}
    </QueryView>
  );
}
