/** La evolución de unos pocos números, una foto al día. Cada gráfica dice qué significa que suba o que baje. */
import { useQuery } from '@tanstack/react-query';
import { useId, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useSessionState } from '../../app/session';
import type { TrendDay } from '../../bindings/TrendDay';
import type { Trends } from '../../bindings/Trends';
import { Pager } from '../../components/Pager';
import { usePage } from '../../components/pages';
import { QueryView } from '../../components/QueryView';
import { Button } from '../../components/Button';
import { DisclosureButton } from '../../components/Disclosure';
import { Empty } from '../../components/States';
import { useTransport } from '../../transport/transport';
import { Chart } from './Chart';
import {
  ceiling,
  dayLabel,
  METRICS,
  pointOf,
  RANGES,
  series,
  windowDays,
  type Metric,
  type Range,
  type Series,
} from './series';
import styles from './Trends.module.css';

/** Si subir es bueno o malo; los PR abiertos no son ni una cosa ni otra. */
const tone = (metric: Metric, difference: number) =>
  difference === 0 || metric === 'pullRequests' ? 'even' : difference > 0 ? 'bad' : 'good';

/** ▲, ▼ o igual: la forma acompaña al texto y al color. */
function Arrow({ difference }: { difference: number }) {
  return (
    <svg viewBox="0 0 16 16" aria-hidden="true" focusable="false">
      <path
        d={
          difference > 0
            ? 'M8 3l6 10H2z'
            : difference < 0
              ? 'M8 13L2 3h12z'
              : 'M3 5h10v2H3zM3 9h10v2H3z'
        }
      />
    </svg>
  );
}

function Figure({
  metric,
  days,
  data,
  top,
  changes,
}: {
  metric: Metric;
  days: readonly number[];
  data: Series;
  top: number;
  changes: readonly number[];
}) {
  const { t, i18n } = useTranslation();
  const id = useId();
  const number = new Intl.NumberFormat(i18n.language);
  const { latest, since, points } = data;
  const title = t(`trends.metric.${metric}.title`);
  const date = (day: number) => dayLabel(day, i18n.language);
  const partial = latest && latest.point.counted < latest.point.total ? latest.point : null;
  let change = '';
  let difference = 0;
  if (latest && since) {
    difference = latest.point.value - since.point.value;
    change = t(difference === 0 ? 'trends.same' : difference > 0 ? 'trends.up' : 'trends.down', {
      count: Math.abs(difference),
      day: date(since.day),
    });
  }
  const label = latest
    ? t('trends.summary', {
        title,
        value: number.format(latest.point.value),
        day: date(latest.day),
      })
    : t('trends.summaryNone', { title });
  return (
    <section className={styles['figure']} aria-labelledby={id}>
      <h2 id={id}>{title}</h2>
      <p className={styles['latest']}>
        {latest ? (
          <>
            <strong>{number.format(latest.point.value)}</strong>
            <span>{t('trends.on', { day: date(latest.day) })}</span>
          </>
        ) : (
          <span>{t('trends.noData')}</span>
        )}
      </p>
      {change && (
        <p className={styles['difference']} data-tone={tone(metric, difference)}>
          <Arrow difference={difference} />
          <span>{change}</span>
        </p>
      )}
      {partial && (
        <p className={styles['muted']}>
          {t('trends.partial', { counted: partial.counted, total: partial.total })}
        </p>
      )}
      {/* Con un solo dato no hay evolución que dibujar. */}
      {points.filter(Boolean).length > 1 && (
        <Chart label={label} days={days} points={points} top={top} changes={changes} />
      )}
      <p className={styles['meaning']}>{t(`trends.metric.${metric}.meaning`)}</p>
    </section>
  );
}

function Table({ days, found }: { days: readonly number[]; found: ReadonlyMap<number, TrendDay> }) {
  const { t, i18n } = useTranslation();
  const [open, setOpen] = useState(false);
  // Lo último, primero.
  const rows = [...days].reverse();
  const { page, size, setPage, setSize } = usePage('trends', rows.length);
  const number = new Intl.NumberFormat(i18n.language);
  const cell = (day: TrendDay | undefined, metric: Metric) => {
    const point = pointOf(day, metric);
    if (!point) {
      return t('trends.noData');
    }
    const value = number.format(point.value);
    return point.counted < point.total
      ? t('trends.partialCell', { value, counted: point.counted, total: point.total })
      : value;
  };
  return (
    <div>
      <DisclosureButton open={open} onClick={() => setOpen(!open)}>
        {t('trends.table')}
      </DisclosureButton>
      {open && (
        <>
          <div
            className={styles['scroll']}
            role="region"
            aria-label={t('trends.table')}
            tabIndex={0}
          >
            <table className={styles['table']}>
              <thead>
                <tr>
                  <th scope="col">{t('trends.day')}</th>
                  {METRICS.map((metric) => (
                    <th key={metric} scope="col">
                      {t(`trends.metric.${metric}.short`)}
                    </th>
                  ))}
                </tr>
              </thead>
              <tbody>
                {rows.slice(page * size, (page + 1) * size).map((day) => (
                  <tr key={day}>
                    <th scope="row">
                      {dayLabel(day, i18n.language)}
                      {found.get(day)?.scopeChanged && (
                        <span className={styles['muted']}> {t('trends.changedCell')}</span>
                      )}
                    </th>
                    {METRICS.map((metric) => (
                      <td key={metric}>{cell(found.get(day), metric)}</td>
                    ))}
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
          {rows.length > size && (
            <Pager
              label={t('trends.table')}
              total={rows.length}
              page={page}
              size={size}
              onPage={setPage}
              onSize={setSize}
            />
          )}
        </>
      )}
    </div>
  );
}

function History({ trends }: { trends: Trends }) {
  const { t, i18n } = useTranslation();
  const [range, setRange] = useSessionState<Range>('trends.range', '30');
  const days = windowDays(trends, range);
  const found = new Map(trends.days.map((day) => [day.day, day]));
  const all = METRICS.map((metric) => [metric, series(days, found, metric)] as const);
  const changes = days.flatMap((day, index) => (found.get(day)?.scopeChanged ? [index] : []));
  const gaps = days.filter((day) => !found.has(day)).length;
  return (
    <>
      <div className={styles['range']} role="group" aria-label={t('trends.range')}>
        {RANGES.map((each) => (
          <button
            key={each}
            type="button"
            aria-pressed={each === range}
            onClick={() => setRange(each)}
          >
            {t('trends.days', { count: Number(each) })}
          </button>
        ))}
      </div>
      {days.length === 0 ? (
        <Empty
          glyph="trends"
          action={
            range !== '365' && (
              <Button onClick={() => setRange('365')}>{t('trends.days', { count: 365 })}</Button>
            )
          }
        >
          {t('trends.noneInRange')}
        </Empty>
      ) : (
        <>
          <ul className={styles['notes']}>
            {all.every(([, data]) => data.points.filter(Boolean).length < 2) && (
              <li>{t('trends.oneDay')}</li>
            )}
            {gaps > 0 && <li>{t('trends.gaps', { count: gaps })}</li>}
            {changes.map((index) => (
              <li key={index}>
                {t('trends.changed', { day: dayLabel(days[index] ?? 0, i18n.language) })}
              </li>
            ))}
          </ul>
          <div className={styles['figures']}>
            {all.map(([metric, data]) => (
              <Figure
                key={metric}
                metric={metric}
                days={days}
                data={data}
                // Cada una con su escala, escrita a la izquierda: así se ve moverse también la de pocos casos.
                top={ceiling(data.points)}
                changes={changes}
              />
            ))}
          </div>
          <Table days={days} found={found} />
        </>
      )}
    </>
  );
}

export function TrendsPage() {
  const { t } = useTranslation();
  const transport = useTransport();
  // Va bajo «core»: con datos nuevos se vuelve a pedir.
  const query = useQuery({ queryKey: ['core', 'trends'], queryFn: () => transport.trends() });
  return (
    <QueryView query={query}>
      {(trends) => (
        <div className={styles['page']}>
          <p className={styles['about']}>{t('trends.about', { count: trends.retentionDays })}</p>
          {trends.days.length === 0 ? (
            <Empty glyph="trends">{t('trends.empty')}</Empty>
          ) : (
            <History trends={trends} />
          )}
        </div>
      )}
    </QueryView>
  );
}
