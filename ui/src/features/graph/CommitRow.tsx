/** Un cambio en una línea: ramas y versiones, dibujo, mensaje, CI, quién, cuál y cuándo. */
import { memo } from 'react';
import { useTranslation } from 'react-i18next';
import type { GraphCommit } from '../../bindings/GraphCommit';
import { Badge } from '../../components/Badge';
import { RowButton } from '../../components/RowButton';
import { dateTime, shortDate } from '../../format/format';
import { useNowText } from '../../format/now';
import { CI_TONES } from './CiState';
import styles from './Graph.module.css';
import { GraphDrawing, laneClass } from './GraphDrawing';
import type { LaneRow } from './lanes';
import { initials } from './refs';

/** Cuántas etiquetas caben a la vista; el resto se cuenta. */
const SHOWN_REFS = 2;

export function TagIcon() {
  return (
    <svg className={styles['tagIcon']} viewBox="0 0 16 16" aria-hidden="true" focusable="false">
      <path d="M2 2h5.5L14 8.5 8.500 14 2 7.5zM5 5v.2" />
    </svg>
  );
}

function Refs({ commit, lane }: { commit: GraphCommit; lane: number }) {
  const { t } = useTranslation();
  const refs = [
    ...commit.branches.map((name) => ({ name, tag: false })),
    ...commit.tags.map((name) => ({ name, tag: true })),
  ];
  const rest = refs.slice(SHOWN_REFS);
  return (
    <span className={styles['refs']}>
      {refs.slice(0, SHOWN_REFS).map(({ name, tag }) => (
        <span
          key={`${tag}${name}`}
          className={`${styles['ref']} ${laneClass(lane)}`}
          data-tag={tag || undefined}
          title={name}
        >
          {tag && <TagIcon />}
          <span className="visually-hidden">{t(tag ? 'ci.graph.tag' : 'ci.graph.branch')} </span>
          <span className={styles['refName']}>{name}</span>
        </span>
      ))}
      {rest.length > 0 && (
        <span className={styles['more']} title={rest.map(({ name }) => name).join(', ')}>
          <span aria-hidden="true">+{rest.length}</span>
          <span className="visually-hidden">{rest.map(({ name }) => name).join(', ')}</span>
        </span>
      )}
    </span>
  );
}

/** La fecha corta, para que todas midan lo mismo; la completa está en el detalle. */
function Day({ at }: { at: number | null }) {
  const { i18n } = useTranslation();
  const text = useNowText((now) => (at === null ? '' : shortDate(at, now, i18n.language)));
  return at === null ? (
    <span className={styles['date']} />
  ) : (
    <time
      className={styles['date']}
      dateTime={new Date(at * 1000).toISOString()}
      title={dateTime(at, i18n.language)}
    >
      {text}
    </time>
  );
}

export const CommitRow = memo(function CommitRow({
  commit,
  row,
  width,
  merges,
  dimmed,
  selected,
  match,
  current,
  broke,
  onOpen,
}: {
  commit: GraphCommit;
  row: LaneRow;
  /** Carriles de todo el grafo: el dibujo mide lo mismo en cada fila. */
  width: number;
  /** Qué une, si es una fusión. */
  merges: string | null;
  dimmed: boolean;
  selected: boolean;
  /** Coincide con la búsqueda; `current`, además es el resultado en el que se está. */
  match: boolean;
  current: boolean;
  /** En este cambio empezó a fallar una rama. */
  broke: boolean;
  onOpen: (sha: string) => void;
}) {
  const { t } = useTranslation();
  const status = commit.ci?.status;
  return (
    <li className={styles['commit']} data-dimmed={dimmed || undefined}>
      <div
        className={styles['row']}
        data-clickable=""
        data-selected={selected ? '' : undefined}
        data-broke={broke || undefined}
        data-match={match || undefined}
        data-current={current || undefined}
        title={commit.message}
      >
        <Refs commit={commit} lane={row.lane} />
        <GraphDrawing row={row} width={width} />
        <RowButton rowKey={row.sha} selected={selected} onOpen={() => onOpen(row.sha)}>
          <span className={styles['line']}>
            {broke && <Badge tone="danger">{t('ci.graph.broke')}</Badge>}
            <span className={styles['message']}>{commit.message}</span>
            {commit.pullRequest && (
              <span className={styles['pr']}>
                {t('ci.graph.pr', { number: commit.pullRequest.number })}
              </span>
            )}
          </span>
        </RowButton>
        {merges && <span className="visually-hidden">{merges}</span>}
        <span className={styles['ci']}>
          {status && status !== 'noRuns' && (
            <Badge tone={CI_TONES[status]}>
              <span className="visually-hidden">{t(`ci.graph.state.${status}`)}</span>
            </Badge>
          )}
        </span>
        <span className={styles['author']}>
          {commit.author && (
            <>
              <span className={styles['initials']} aria-hidden="true">
                {initials(commit.author)}
              </span>
              <span className="visually-hidden">{t('ci.graph.by', { author: commit.author })}</span>
            </>
          )}
        </span>
        <code className={styles['sha']}>{row.sha.slice(0, 7)}</code>
        <Day at={commit.date} />
      </div>
    </li>
  );
});
