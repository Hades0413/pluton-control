import { useTranslation } from 'react-i18next';
import type { CiStatus } from '../../bindings/CiStatus';
import type { RepoReport } from '../../bindings/RepoReport';
import { Age } from '../../components/Age';
import { Badge, type Tone } from '../../components/Badge';
import { RowButton } from '../../components/RowButton';
import { Available, Unknown } from '../../components/States';
import styles from './Repos.module.css';

export const SEVERITIES = ['critical', 'high', 'medium', 'low'] as const;

const CI_TONES: Record<CiStatus, Tone> = { passing: 'ok', broken: 'danger', noRuns: 'neutral' };

/** La fecha más antigua entre los datos de la fila. */
function oldest({ health }: RepoReport): number | null {
  const dates = Object.values(health.updated).filter((at): at is number => at !== null);
  return dates.length > 0 ? Math.min(...dates) : null;
}

/** El nombre de la columna: a la vista en estrecho; en ancho ya está en la cabecera. */
function Name({ text }: { text: string }) {
  return <span className={styles['cellName']}>{text} </span>;
}

export function RepoRow({
  report,
  selected,
  onOpen,
}: {
  report: RepoReport;
  selected: boolean;
  onOpen: () => void;
}) {
  const { t } = useTranslation();
  const { repo, health } = report;
  const name = `${repo.owner}/${repo.name}`;
  return (
    <div className={styles['row']} data-clickable="" data-selected={selected ? '' : undefined}>
      <div className={styles['repo']}>
        <RowButton rowKey={repo.id} selected={selected} onOpen={onOpen}>
          <span className={styles['name']}>{name}</span>
        </RowButton>
        <span className={styles['meta']}>
          {[t(`visibility.${repo.visibility}`), ...repo.labels.map((label) => t(`label.${label}`))]
            .concat(repo.archived ? [t('repos.archived')] : [])
            .join(', ')}
        </span>
      </div>
      {health.dependabot.state === 'known' ? (
        SEVERITIES.map((severity) => {
          const count = health.dependabot.state === 'known' ? health.dependabot.value[severity] : 0;
          return (
            <span
              key={severity}
              className={`${styles['cell']} ${count > 0 ? styles[severity] : styles['none']}`}
            >
              <Name text={t(`repos.severity.${severity}`)} />
              {count}
            </span>
          );
        })
      ) : (
        <span className={styles['alerts']}>
          <Name text={t('repos.dependabot')} />
          <Unknown state={health.dependabot.state} />
        </span>
      )}
      <span className={styles['cell']}>
        <Name text={t('repos.secrets')} />
        <Available value={health.secrets}>
          {(count) =>
            count > 0 ? (
              <Badge tone="danger">{count}</Badge>
            ) : (
              <span className={styles['none']}>0</span>
            )
          }
        </Available>
      </span>
      <span className={styles['cell']}>
        <Name text={t('repos.pullRequests')} />
        <Available value={health.openPullRequests}>{(count) => count}</Available>
      </span>
      <span className={styles['cell']}>
        <Name text={t('repos.ci')} />
        <Available value={health.defaultBranchCi}>
          {(status) => <Badge tone={CI_TONES[status]}>{t(`ciStatus.${status}`)}</Badge>}
        </Available>
      </span>
      <span className={styles['end']}>
        <Age at={oldest(report)} />
      </span>
    </div>
  );
}
