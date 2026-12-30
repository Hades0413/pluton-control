/** El único sitio donde se dice cómo están los datos, y desde donde se pueden pedir de nuevo. */
import { lazy, Suspense, useEffect, useId, useState } from 'react';
import { useTranslation } from 'react-i18next';
import type { DataStatus } from '../bindings/DataStatus';
import { Age } from '../components/Age';
import { Badge } from '../components/Badge';
import { Button } from '../components/Button';
import { DisclosureButton } from '../components/Disclosure';
import { Glyph, Planet, type GlyphName } from '../components/Icon';
import { ErrorState } from '../components/States';
import { useNow } from '../format/now';
import { errorCode, useTransport, type TransportErrorCode } from '../transport/transport';
import styles from './DataNotice.module.css';
import {
  currentFailures,
  dataState,
  failureMarks,
  isUrgent,
  oldestSource,
  withoutFailures,
  type DataState,
} from './dataState';
import { useAccounts, useDataStatus, useRefreshCore, useRepos, useSyncActivity } from './queries';

// Solo se enseñan cuando algo falla: no van en la carga inicial.
const Failures = lazy(async () => ({ default: (await import('./Failures')).Failures }));

const GLYPHS: Partial<Record<DataState, GlyphName>> = {
  offline: 'offline',
  problem: 'warning',
  stale: 'warning',
  partial: 'warning',
  ok: 'ok',
};

/** Cuántos repositorios faltan, sobre el total si se conoce. */
function Progress({ pending }: { pending: number }) {
  const { t } = useTranslation();
  const total = useRepos().data?.repos.length ?? 0;
  if (total < pending || total === 0) {
    return <span>{t('data.pending', { count: pending })}</span>;
  }
  return (
    <span className={styles['progressLine']}>
      {t('data.progress', { done: total - pending, total })}
      <progress
        className={styles['progress']}
        max={total}
        value={total - pending}
        aria-label={t('data.progressLabel')}
      />
    </span>
  );
}

/** Lo que pasa y, cuando no está al día, por qué. */
function Explanation({ data, state }: { data: DataStatus; state: DataState }) {
  const { t } = useTranslation();
  const accounts = useAccounts().data?.accounts ?? [];
  if (state === 'stale') {
    const oldest = oldestSource(data.sources);
    const owner = accounts.find((account) => account.id === oldest?.accountId)?.owner;
    return (
      <p>
        {oldest && owner
          ? t('data.why.staleSource', {
              resource: t(`data.resource.${oldest.resource}`),
              owner,
            })
          : ''}{' '}
        {t('data.why.stale')}
      </p>
    );
  }
  return state === 'requested' ||
    state === 'offline' ||
    state === 'never' ||
    state === 'partial' ? (
    <p>{t(`data.why.${state}`)}</p>
  ) : null;
}

function Bar({ data: latest }: { data: DataStatus }) {
  const { t } = useTranslation();
  const transport = useTransport();
  const activity = useSyncActivity().data;
  const refresh = useRefreshCore();
  // Segundos que faltaban cuando el núcleo ignoró la última petición.
  const [ignored, setIgnored] = useState<number | null>(null);
  const [failure, setFailure] = useState<TransportErrorCode | null>(null);
  const [reasonOpen, setReasonOpen] = useState(false);
  const reasonId = useId();
  const now = Math.floor(useNow() / 1000);
  const refreshing = activity?.refreshing === true;
  const [previous, setPrevious] = useState<ReadonlySet<string> | null>(null);
  if (refreshing !== (previous !== null)) {
    setPrevious(refreshing ? failureMarks(latest.sources) : null);
  }
  const data = previous
    ? { ...latest, sources: withoutFailures(latest.sources, previous) }
    : latest;
  const state = dataState(data, now, refreshing);
  // Sin conexión ya lo dice el estado: no se repite fuente por fuente.
  const failures = currentFailures(data.sources).filter(
    ({ error }) => state !== 'offline' || error !== 'network',
  );
  const urgent = isUrgent(data.sources);
  const busy = state === 'requested' || state === 'updating' || activity?.syncing === true;
  const glyph = GLYPHS[state];
  const reasoned = ['requested', 'offline', 'never', 'stale', 'partial'].includes(state);
  useEffect(() => {
    if (ignored === null) {
      return undefined;
    }
    const timer = window.setTimeout(() => setIgnored(null), ignored * 1000);
    return () => window.clearTimeout(timer);
  }, [ignored]);
  return (
    <div
      className={`${styles['notice']} ${styles[state]} ${urgent ? styles['urgent'] : ''}`}
      data-state={state}
      data-urgent={urgent || undefined}
    >
      <div className={styles['row']}>
        {glyph ? <Glyph name={glyph} /> : <Planet spinning={busy} />}
        <p className={styles['line']}>
          <strong role="status">{t(`data.state.${state}`)}</strong>
          {data.updatedAt !== null && (
            <span>
              {t('data.updated')} <Age at={data.updatedAt} />
            </span>
          )}
          {/* En los demás estados el mensaje ya lo explica. */}
          {!data.complete && state === 'stale' && data.pendingRepos === 0 && (
            <Badge tone="warning">{t('data.incomplete')}</Badge>
          )}
          {data.pendingRepos > 0 && <Progress pending={data.pendingRepos} />}
          {reasoned && (
            // Donde no cabe, el motivo se pide.
            <span className={styles['toggle']}>
              <DisclosureButton
                open={reasonOpen}
                aria-controls={reasonId}
                onClick={() => setReasonOpen(!reasonOpen)}
              >
                {t('data.whyToggle')}
              </DisclosureButton>
            </span>
          )}
        </p>
        {reasoned && (
          <div id={reasonId} className={styles['why']} data-open={reasonOpen ? '' : undefined}>
            <Explanation data={data} state={state} />
          </div>
        )}
        <Button
          disabled={state === 'requested'}
          onClick={() => {
            setFailure(null);
            setIgnored(null);
            transport.syncNow().then(
              ({ accepted, retryAfterSecs }) => {
                setIgnored(accepted ? null : retryAfterSecs);
                void refresh('activity');
              },
              (error: unknown) => setFailure(errorCode(error)),
            );
          }}
        >
          <Glyph name="refresh" />
          <span className={styles['buttonText']}>{t('sync.now')}</span>
        </Button>
        <div className={styles['more']}>
          {/* Siempre presente: un aviso que aparece de golpe no siempre se anuncia. */}
          <p className={styles['ignored']} role="status">
            {ignored === null ? '' : t('sync.tooSoon', { count: ignored })}
          </p>
          {failures.length > 0 && (
            <Suspense>
              <Failures failures={failures} urgent={urgent} />
            </Suspense>
          )}
          {failure && <ErrorState code={failure} />}
        </div>
      </div>
    </div>
  );
}

export function DataNotice() {
  const data = useDataStatus().data;
  return data && data.sources.length > 0 ? <Bar data={data} /> : null;
}
