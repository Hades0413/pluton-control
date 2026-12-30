/**
 * La validación de las respuestas de `planning.ts`. Va en su propio trozo: solo se carga al usar esas pantallas. Como en
 * `schemas.ts`, cada esquema coincide en los dos sentidos con el tipo generado desde Rust.
 */
import { z } from 'zod/mini';
import type { AuditReport } from '../bindings/AuditReport';
import type { Calendar } from '../bindings/Calendar';
import type { CalendarExport } from '../bindings/CalendarExport';
import type { Inventory } from '../bindings/Inventory';
import { contract } from './schemas';

const count = z.number();
const time = z.nullable(z.number());
const repoRef = z.object({ id: z.string(), owner: z.string(), name: z.string() });

const rule = z.enum([
  'secretScanning',
  'noEnvFiles',
  'dependabotAlerts',
  'branchProtection',
  'safePullRequestTarget',
  'pinnedActions',
  'workflowPermissions',
  'ciPresent',
  'secretScanInCi',
  'dependabotConfig',
  'lockfile',
  'gitignore',
  'securityPolicy',
  'license',
  'jobTimeouts',
  'readme',
]);
const level = z.enum(['important', 'recommended', 'off']);

const outcome = z.discriminatedUnion('state', [
  z.object({ state: z.literal('pass') }),
  z.object({ state: z.literal('fail') }),
  z.object({
    state: z.literal('unknown'),
    reason: z.enum(['notChecked', 'noPermission', 'plan', 'incomplete']),
  }),
  z.object({
    state: z.literal('notApplicable'),
    reason: z.enum([
      'archived',
      'fork',
      'empty',
      'noCode',
      'notPublic',
      'noWorkflows',
      'noDependencies',
    ]),
  }),
]);

export const auditSchema = contract<AuditReport>()(
  z.object({
    repos: z.array(
      z.object({
        repo: repoRef,
        visibility: z.enum(['public', 'private', 'internal']),
        url: z.string(),
        checkedAt: time,
        checks: z.array(z.object({ rule, level, outcome, detail: z.array(z.string()) })),
        dependabotYml: z.nullable(z.string()),
      }),
    ),
    rules: z.array(
      z.object({
        rule,
        level,
        failing: count,
        passing: count,
        unknown: count,
        notApplicable: count,
      }),
    ),
    pending: count,
    checkedAt: time,
    running: z.boolean(),
    error: z.nullable(
      z.enum([
        'network',
        'slow',
        'rateLimited',
        'unauthorized',
        'forbidden',
        'server',
        'invalidResponse',
        'keyring',
      ]),
    ),
  }),
);

export const calendarSchema = contract<Calendar>()(
  z.object({
    entries: z.array(
      z.object({
        id: z.nullable(z.number()),
        accountId: z.nullable(z.string()),
        name: z.string(),
        date: z.string(),
        purpose: z.string(),
        renewAt: z.string(),
        noticeDays: z.number(),
        daysLeft: z.number(),
        status: z.enum(['expired', 'soon', 'later']),
      }),
    ),
  }),
);

export const exportSchema = contract<CalendarExport>()(z.object({ path: z.string(), count }));

const reason = z.discriminatedUnion('kind', [
  z.object({ kind: z.literal('inactive'), months: count }),
  z.object({ kind: z.literal('noPullRequests') }),
  z.object({ kind: z.literal('noCi') }),
  z.object({ kind: z.literal('openAlerts'), count }),
]);
const candidate = z.object({
  repo: repoRef,
  url: z.string(),
  lastActivity: time,
  reasons: z.array(reason),
});

export const inventorySchema = contract<Inventory>()(
  z.object({
    months: count,
    choices: z.array(count),
    suggested: z.array(candidate),
    kept: z.array(candidate),
  }),
);
