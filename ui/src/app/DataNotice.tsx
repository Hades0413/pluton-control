/** El único sitio donde se dice cómo están los datos, y desde donde se pueden pedir de nuevo. */
import { useId, useState } from 'react';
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
  oldestSource,
  type DataState,
  type Request,
  type SourceFailure,
} from './dataState';
import { useAccounts, useDataStatus, useRepos } from './queries';
import { useSessionState } from './session';

const GLYPHS: Partial<Record<DataState, GlyphName>> = {
  offline: 'offline',
  problem: 'warning',
  stale: 'warning',
  ok: 'ok',
};

function Failures({ failures }: { failures: SourceFailure[] }) {
  const { t } = useTranslation();
  const accounts = useAccounts().data?.accounts ?? [];
  return (
    <ul className={styles['failures']}>
      {failures.map(({ error, accountIds, resources }) => {
        const owners = accounts
          .filter((account) => accountIds.includes(account.id))
          .map((account) => account.owner);
        return (
          <li key={error} className={styles['failure']}>
            <Badge tone="danger">{t(`syncError.${error}`)}</Badge>
            <span>
              {[owners.join(', '), resources.map((each) => t(`data.resource.${each}`)).join(', ')]
                .filter(Boolean)
                .join(': ')}
              {'. '}
              {t(`syncAdvice.${error}`)}
            </span>
          </li>
        );
      })}
    </ul>
  );
}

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
  return state === 'requested' || state === 'offline' || state === 'never' ? (
    <p>{t(`data.why.${state}`)}</p>
  ) : null;
}

function Bar({ data }: { data: DataStatus }) {
  const { t } = useTranslation();
  const transport = useTransport();
  const [request, setRequest] = useSessionState<Request | null>('sync.request', null);
  const [failure, setFailure] = useState<TransportErrorCode | null>(null);
  const [reasonOpen, setReasonOpen] = useState(false);
  const reasonId = useId();
  const now = Math.floor(useNow() / 1000);
  const state = dataState(data, now, request);
  const failures = currentFailures(data.sources);
  const busy = state === 'requested' || state === 'updating';
  const glyph = GLYPHS[state];
  const reasoned = ['requested', 'offline', 'never', 'stale'].includes(state);
  return (
    <div className={`${styles['notice']} ${styles[state]}`} data-state={state}>
      <div className={styles['row']}>
        {glyph ? <Glyph name={glyph} /> : <Planet spinning={busy} />}
        <p className={styles['line']}>
          <strong role="status">{t(`data.state.${state}`)}</strong>
          {data.updatedAt !== null && (
            <span>
              {t('data.updated')} <Age at={data.updatedAt} />
            </span>
          )}
          {!data.complete && <Badge tone="warning">{t('data.incomplete')}</Badge>}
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
            transport.syncNow().then(
              () => setRequest({ at: Math.floor(Date.now() / 1000), updatedAt: data.updatedAt }),
              (error: unknown) => setFailure(errorCode(error)),
            );
          }}
        >
          <Glyph name="refresh" />
          <span className={styles['buttonText']}>{t('sync.now')}</span>
        </Button>
      </div>
      {failures.length > 0 && <Failures failures={failures} />}
      {failure && <ErrorState code={failure} />}
    </div>
  );
}

export function DataNotice() {
  const data = useDataStatus().data;
  return data && data.sources.length > 0 ? <Bar data={data} /> : null;
}
