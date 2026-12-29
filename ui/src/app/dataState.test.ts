import { describe, expect, it } from 'vitest';
import type { DataStatus } from '../bindings/DataStatus';
import { dataState, oldestSource, REQUEST_SECS, STALE_SECS } from './dataState';

const NOW = 1_800_000_000;
const source = (lastOk: number | null) =>
  ({ accountId: '1', resource: 'repos', lastOk, lastError: null }) as DataStatus['sources'][number];
const status = (values: Partial<DataStatus> = {}) =>
  ({ updatedAt: NOW, pendingRepos: 0, sources: [source(NOW)], ...values }) as DataStatus;

describe('the state of the data', () => {
  it('is up to date, old or never read by the age of the oldest data', () => {
    expect(dataState(status(), NOW, null)).toBe('ok');
    expect(dataState(status({ updatedAt: NOW - STALE_SECS - 1 }), NOW, null)).toBe('stale');
    expect(dataState(status({ updatedAt: null }), NOW, null)).toBe('never');
  });

  it('says first that there is no network, then what is still being read', () => {
    const offline = { ...source(null), lastError: { error: 'network' as const, at: NOW } };

    expect(dataState(status({ sources: [offline], pendingRepos: 3 }), NOW, null)).toBe('offline');
    expect(dataState(status({ pendingRepos: 3 }), NOW, null)).toBe('updating');
  });

  it('shows the request until something arrives or it takes too long', () => {
    const request = { at: NOW, updatedAt: NOW - 1000 };
    const same = status({ updatedAt: NOW - 1000 });

    expect(dataState(same, NOW + 1, request)).toBe('requested');
    expect(dataState(same, NOW + REQUEST_SECS, request)).not.toBe('requested');
    expect(dataState(status(), NOW + 1, request)).toBe('ok');
  });

  it('knows which source holds the age back', () => {
    expect(oldestSource([source(20), source(null), source(10)])?.lastOk).toBe(10);
  });
});
