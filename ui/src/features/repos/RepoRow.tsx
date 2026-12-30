import { useTranslation } from 'react-i18next';
import type { RepoReport } from '../../bindings/RepoReport';
import { Age } from '../../components/Age';
import { Glyph, type GlyphName } from '../../components/Icon';
import { RepoName } from '../../components/RepoName';
import { RowButton } from '../../components/RowButton';
import styles from './Repos.module.css';
import { repoVerdict, type Level } from './verdict';

export const SEVERITIES = ['critical', 'high', 'medium', 'low'] as const;

/** Una forma por nivel, además del color y del nombre. */
export const LEVEL_GLYPHS: Record<Level, GlyphName> = {
  critical: 'critical',
  broken: 'ci',
  high: 'warning',
  unwatched: 'eyeOff',
  unknown: 'unknown',
  low: 'neutral',
  ok: 'ok',
};

/** La fecha más antigua entre los datos de la fila. */
function oldest({ health }: RepoReport): number | null {
  const dates = Object.values(health.updated).filter((at): at is number => at !== null);
  return dates.length > 0 ? Math.min(...dates) : null;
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
  const { level, reasons } = repoVerdict(report);
  const [main, ...others] = reasons;
  const pulls = health.openPullRequests.state === 'known' ? health.openPullRequests.value : 0;
  const facts = [
    ...others.map(({ key, count }) => t(`verdict.reason.${key}`, { count })),
    ...(pulls > 0 ? [t('verdict.pulls', { count: pulls })] : []),
  ];
  return (
    <div className={styles['row']} data-clickable="" data-selected={selected ? '' : undefined}>
      <span className={`${styles['level']} ${styles[level]}`}>
        <Glyph name={LEVEL_GLYPHS[level]} large />
      </span>
      <div className={styles['repo']}>
        <RowButton rowKey={repo.id} selected={selected} onOpen={onOpen}>
          <span className={styles['heading']}>
            <span className={styles['name']}>
              <RepoName owner={repo.owner} name={repo.name} />
            </span>
            <span className={styles['verdict']}>
              <strong className={styles[level]}>{t(`verdict.level.${level}`)}</strong>
              {main && `: ${t(`verdict.reason.${main.key}`, { count: main.count })}`}
            </span>
          </span>
        </RowButton>
        {facts.length > 0 && (
          <ul className={styles['facts']}>
            {facts.map((fact) => (
              <li key={fact}>{fact}</li>
            ))}
          </ul>
        )}
      </div>
      <div className={styles['end']}>
        <span>
          {[t(`visibility.${repo.visibility}`), ...repo.labels.map((label) => t(`label.${label}`))]
            .concat(repo.archived ? [t('repos.archived')] : [])
            .join(', ')}
        </span>
        <span className={styles['when']}>
          <Age at={oldest(report)} />
        </span>
      </div>
    </div>
  );
}
