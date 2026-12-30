import { describe, expect, it } from 'vitest';
import type { DataStatus } from '../bindings/DataStatus';
import {
  dataState,
  failureMarks,
  isUrgent,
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

  it('is urgent when nothing can be read or the person has to act', () => {
    const failed = (error: 'slow' | 'keyring') => ({
      ...source(null),
      lastError: { error, at: NOW },
    });
    expect(isUrgent([failed('slow'), source(NOW)])).toBe(false);
    expect(isUrgent([failed('slow')])).toBe(true);
    expect(isUrgent([failed('keyring'), source(NOW)])).toBe(true);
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
