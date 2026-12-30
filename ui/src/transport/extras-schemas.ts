/** Lo mismo que `schemas.ts`, para «Tendencias», los temas y «Mi PC». */
import { z } from 'zod/mini';
import type { PcReport } from '../bindings/PcReport';
import type { ThemeCatalog } from '../bindings/ThemeCatalog';
import type { ThemeProblem } from '../bindings/ThemeProblem';
import type { ThemeSaved } from '../bindings/ThemeSaved';
import type { Trends } from '../bindings/Trends';
import { contract } from './schemas';

const count = z.number();
const measure = z.object({ value: count, counted: count, total: count });

export const trendsSchema = contract<Trends>()(
  z.object({
    today: count,
    retentionDays: count,
    days: z.array(
      z.object({
        day: count,
        scopeChanged: z.boolean(),
        alerts: z.nullable(
          z.object({
            critical: count,
            high: count,
            medium: count,
            low: count,
            counted: count,
            total: count,
          }),
        ),
        pullRequests: z.nullable(measure),
        broken: z.nullable(measure),
      }),
    ),
  }),
);

const key = z.string();

const problemSchema = contract<ThemeProblem>()(
  z.discriminatedUnion('kind', [
    z.object({ kind: z.literal('unreadable') }),
    z.object({ kind: z.literal('tooLarge') }),
    z.object({ kind: z.literal('fileName') }),
    z.object({ kind: z.literal('syntax'), line: z.nullable(z.number()) }),
    z.object({ kind: z.literal('unknownKey'), key }),
    z.object({ kind: z.literal('missingColor'), key }),
    z.object({ kind: z.literal('badColor'), key }),
    z.object({ kind: z.literal('badName') }),
    z.object({ kind: z.literal('badBase') }),
    z.object({
      kind: z.literal('contrast'),
      foreground: key,
      background: key,
      ratio: count,
      required: count,
    }),
  ]),
);

export const themeCatalogSchema = contract<ThemeCatalog>()(
  z.object({
    folder: z.nullable(z.string()),
    themes: z.array(
      z.object({
        id: z.string(),
        theme: z.nullable(
          z.object({
            name: z.string(),
            base: z.enum(['dark', 'light']),
            // Solo colores: es lo que se escribe en el estilo del documento.
            colors: z.record(
              z.string().check(z.regex(/^[a-z-]+$/)),
              z.string().check(z.regex(/^#[0-9a-f]{6}$/)),
            ),
          }),
        ),
        problems: z.array(problemSchema),
      }),
    ),
  }),
);

export const themeSavedSchema = contract<ThemeSaved>()(
  z.object({ id: z.nullable(z.string()), problems: z.array(problemSchema) }),
);

export const pcReportSchema = contract<PcReport>()(
  z.object({
    enabled: z.boolean(),
    status: z.nullable(
      z.object({
        disks: z.array(z.object({ mount: z.string(), total: count, available: count })),
        memory: z.nullable(z.object({ total: count, available: count })),
        uptimeSecs: z.nullable(z.number()),
        rebootRequired: z.nullable(z.boolean()),
        updates: z.nullable(
          z.object({ lines: z.array(z.string()), writtenAt: z.nullable(z.number()) }),
        ),
      }),
    ),
  }),
);
