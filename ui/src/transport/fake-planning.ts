/** El auditor, el calendario y la limpieza del transporte de las pruebas. */
import type { ArchiveCandidate } from '../bindings/ArchiveCandidate';
import type { AuditReport } from '../bindings/AuditReport';
import type { Calendar } from '../bindings/Calendar';
import type { Expiration } from '../bindings/Expiration';
import type { Inventory } from '../bindings/Inventory';
import type { PlanningTransport } from './planning';
import type { Transport, TransportErrorCode } from './transport';

export interface PlanningData {
  audit: AuditReport;
  calendar: Calendar;
  inventory: Inventory;
}

export const emptyPlanning = (): PlanningData => ({
  audit: {
    repos: [],
    rules: [],
    pending: 0,
    checkedAt: null,
    running: false,
    error: null,
  },
  calendar: { entries: [] },
  inventory: { months: 6, choices: [3, 6, 12, 24], suggested: [], kept: [] },
});

export function fakePlanning({
  answer,
  reject,
  changed,
  data,
}: {
  answer: <T>(operation: keyof Transport, value: () => T) => Promise<T>;
  reject: (code: TransportErrorCode) => never;
  changed: () => void;
  data: () => PlanningData;
}): PlanningTransport {
  const done = <T>(value: T) => {
    changed();
    return value;
  };
  const move = (from: ArchiveCandidate[], to: ArchiveCandidate[], id: string) => {
    const at = from.findIndex(({ repo }) => repo.id === id);
    if (at < 0) {
      reject('notFound');
    }
    to.push(...from.splice(at, 1));
  };
  return {
    audit: () => answer('audit', () => data().audit),
    runAudit: () =>
      answer('runAudit', () => {
        data().audit.running = true;
        return done(undefined);
      }),
    setAuditRule: (rule, level) =>
      answer('setAuditRule', () => {
        const report = data().audit;
        for (const summary of report.rules) {
          if (summary.rule === rule) {
            summary.level = level;
          }
        }
        for (const repo of report.repos) {
          // Como el núcleo: lo apagado no se comprueba.
          repo.checks = repo.checks
            .filter((check) => check.rule !== rule || level !== 'off')
            .map((check) => (check.rule === rule ? { ...check, level } : check));
        }
        return done(undefined);
      }),
    calendar: () => answer('calendar', () => data().calendar),
    saveExpiration: (entry) =>
      answer('saveExpiration', () => {
        if (!entry.name.trim() || !/^\d{4}-\d{2}-\d{2}$/.test(entry.date)) {
          reject('entryInvalid');
        }
        if (/gh[pousr]_\w{16,}|github_pat_|sk-\w{16,}/.test(Object.values(entry).join(' '))) {
          reject('entryCredential');
        }
        const list = data().calendar.entries;
        const id = entry.id ?? Math.max(0, ...list.map((each) => each.id ?? 0)) + 1;
        const saved: Expiration = {
          id,
          accountId: null,
          name: entry.name.trim(),
          date: entry.date,
          purpose: entry.purpose,
          renewAt: entry.renewAt,
          noticeDays: entry.noticeDays ?? 14,
          daysLeft: 30,
          status: 'later',
        };
        data().calendar.entries = [...list.filter((each) => each.id !== id), saved];
        return done(id);
      }),
    deleteExpiration: (id) =>
      answer('deleteExpiration', () => {
        const calendar = data().calendar;
        calendar.entries = calendar.entries.filter((each) => each.id !== id);
        return done(undefined);
      }),
    exportCalendar: (path) =>
      answer('exportCalendar', () => {
        if (!/^(\/|~\/).*\.ics$/i.test(path)) {
          reject('exportPath');
        }
        return { path, count: data().calendar.entries.length };
      }),
    inventory: () => answer('inventory', () => data().inventory),
    setRepoKept: (repoId, kept) =>
      answer('setRepoKept', () => {
        const { suggested, kept: list } = data().inventory;
        move(kept ? suggested : list, kept ? list : suggested, repoId);
        return done(undefined);
      }),
    setInventoryMonths: (months) =>
      answer('setInventoryMonths', () => {
        data().inventory.months = months;
        return done(undefined);
      }),
  };
}
