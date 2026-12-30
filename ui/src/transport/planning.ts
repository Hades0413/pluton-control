/** El auditor, el calendario de caducidades y la limpieza: sus órdenes. */
import type { InvokeArgs } from '@tauri-apps/api/core';
import { z } from 'zod/mini';
import type { AuditReport } from '../bindings/AuditReport';
import type { AuditRule } from '../bindings/AuditRule';
import type { Calendar } from '../bindings/Calendar';
import type { CalendarExport } from '../bindings/CalendarExport';
import type { ExpirationDraft } from '../bindings/ExpirationDraft';
import type { Inventory } from '../bindings/Inventory';
import type { RuleLevel } from '../bindings/RuleLevel';

export interface PlanningTransport {
  audit(): Promise<AuditReport>;
  /** Pide una lectura ahora; lo leído llega con los avisos de datos nuevos. */
  runAudit(): Promise<void>;
  setAuditRule(rule: AuditRule, level: RuleLevel): Promise<void>;
  calendar(): Promise<Calendar>;
  saveExpiration(entry: ExpirationDraft): Promise<number>;
  deleteExpiration(id: number): Promise<void>;
  exportCalendar(path: string): Promise<CalendarExport>;
  inventory(): Promise<Inventory>;
  setRepoKept(repoId: string, kept: boolean): Promise<void>;
  setInventoryMonths(months: number): Promise<void>;
}

type Call = <T>(command: string, schema: z.ZodMiniType<T>, args?: InvokeArgs) => Promise<T>;

export function planningTransport(call: Call): PlanningTransport {
  const run = async (command: string, args?: InvokeArgs) => {
    await call(command, z.null(), args);
  };
  const schemas = () => import('./planning-schemas');
  return {
    audit: async () => call('get_audit', (await schemas()).auditSchema),
    runAudit: () => run('run_audit'),
    setAuditRule: (changed, to) => run('set_audit_rule', { rule: changed, level: to }),
    calendar: async () => call('get_calendar', (await schemas()).calendarSchema),
    saveExpiration: (entry) => call('save_expiration', z.number(), { entry }),
    deleteExpiration: (id) => run('delete_expiration', { id }),
    exportCalendar: async (path) =>
      call('export_calendar', (await schemas()).exportSchema, { path }),
    inventory: async () => call('get_inventory', (await schemas()).inventorySchema),
    setRepoKept: (repo, kept) => run('set_repo_kept', { repo, kept }),
    setInventoryMonths: (months) => run('set_inventory_months', { months }),
  };
}
