import { describe, expect, it } from 'vitest';
import type { DataStatus } from '../bindings/DataStatus';
import {
  dataState,
  failureMarks,
  isOverdue,
  isUrgent,
  missingData,
  OVERDUE_SECS,
  restUpToDate,
  oldestSource,
  STALE_SECS,
  withoutFailures,
} from './dataState';

const NOW = 1_800_000_000;
const source = (lastOk: number | null) =>
  ({ accountId: '1', resource: 'repos', lastOk, lastError: null }) as DataStatus['sources'][number];
const status = (values: Partial<DataStatus> = {}) =>
  ({
    updatedAt: NOW,
    complete: true,
    pendingRepos: 0,
    sources: [source(NOW)],
    ...values,
  }) as DataStatus;

describe('the state of the data', () => {
  it('is up to date, old or never read by the age of the oldest data', () => {
    expect(dataState(status(), NOW, false)).toBe('ok');
    expect(dataState(status({ updatedAt: NOW - STALE_SECS - 1 }), NOW, false)).toBe('stale');
    expect(dataState(status({ updatedAt: null }), NOW, false)).toBe('never');
  });

  it('says first that there is no network, then what is still being read', () => {
    const offline = { ...source(null), lastError: { error: 'network' as const, at: NOW } };

    expect(dataState(status({ sources: [offline], pendingRepos: 3 }), NOW, false)).toBe('offline');
    expect(dataState(status({ pendingRepos: 3 }), NOW, false)).toBe('updating');
  });

  it('is offline only if nothing was read after the network failed', () => {
    const failed = { ...source(null), lastError: { error: 'network' as const, at: NOW } };
    expect(dataState(status({ sources: [failed, source(NOW - 1)] }), NOW, false)).toBe('offline');
    expect(dataState(status({ sources: [failed, source(NOW + 1)] }), NOW, false)).toBe('problem');
  });

  it('is partial, never up to date, when something is missing', () => {
    expect(dataState(status({ complete: false }), NOW, false)).toBe('partial');
  });

  it('is urgent only when the person has to act, and overdue after an hour failing', () => {
    const failed = (error: 'slow' | 'keyring', lastOk: number | null = null) => ({
      ...source(lastOk),
      lastError: { error, at: NOW },
    });
    expect(isUrgent([failed('slow')])).toBe(false);
    expect(isUrgent([failed('keyring'), source(NOW)])).toBe(true);
    expect(isOverdue([failed('slow', NOW - 60)], NOW)).toBe(false);
    expect(isOverdue([failed('slow')], NOW)).toBe(false);
    expect(isOverdue([failed('slow', NOW - OVERDUE_SECS - 1)], NOW)).toBe(true);
  });

  it('says what is missing, for whom and since when, merging equal ones', () => {
    const failed = (accountId: string, lastOk: number) => ({
      ...source(lastOk),
      accountId,
      lastError: { error: 'slow' as const, at: NOW },
    });
    expect(missingData([failed('1', NOW - 5), failed('2', NOW - 90)])).toEqual([
      { error: 'slow', accountIds: ['1', '2'], resources: ['repos'], lastOk: NOW - 90 },
    ]);
  });

  it('only says the rest is up to date when it is', () => {
    const failed = { ...source(null), lastError: { error: 'slow' as const, at: NOW } };
    const fine = status({ sources: [failed, source(NOW)], gaps: [] });
    expect(restUpToDate(fine, NOW)).toBe(true);
    expect(restUpToDate(fine, NOW + STALE_SECS + 1)).toBe(false);
    expect(restUpToDate({ ...fine, pendingRepos: 2 }, NOW)).toBe(false);
  });

  it('drops the failures that were already there', () => {
    const sources = [{ ...source(null), lastError: { error: 'server' as const, at: NOW } }];
    const [cleared] = withoutFailures(sources, failureMarks(sources));
    expect(cleared?.lastError).toBeNull();
  });

  it('shows the request while the core is attending it, and only then', () => {
    expect(dataState(status({ pendingRepos: 3 }), NOW, true)).toBe('requested');
    expect(dataState(status(), NOW, false)).toBe('ok');
  });

  it('knows which source holds the age back', () => {
    expect(oldestSource([source(20), source(null), source(10)])?.lastOk).toBe(10);
  });
});
