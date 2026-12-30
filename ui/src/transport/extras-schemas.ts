/** Lo mismo que `schemas.ts`, para «Tendencias», los temas y «Mi PC». */
import { z } from 'zod';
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
        alerts: z
          .object({
            critical: count,
            high: count,
            medium: count,
            low: count,
            counted: count,
            total: count,
          })
          .nullable(),
        pullRequests: measure.nullable(),
        broken: measure.nullable(),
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
    z.object({ kind: z.literal('syntax'), line: z.number().nullable() }),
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
    folder: z.string().nullable(),
    themes: z.array(
      z.object({
        id: z.string(),
        theme: z
          .object({
            name: z.string(),
            base: z.enum(['dark', 'light']),
            // Solo colores: es lo que se escribe en el estilo del documento.
            colors: z.record(z.string().regex(/^[a-z-]+$/), z.string().regex(/^#[0-9a-f]{6}$/)),
          })
          .nullable(),
        problems: z.array(problemSchema),
      }),
    ),
  }),
);

export const themeSavedSchema = contract<ThemeSaved>()(
  z.object({ id: z.string().nullable(), problems: z.array(problemSchema) }),
);

export const pcReportSchema = contract<PcReport>()(
  z.object({
    enabled: z.boolean(),
    status: z
      .object({
        disks: z.array(z.object({ mount: z.string(), total: count, available: count })),
        memory: z.object({ total: count, available: count }).nullable(),
        uptimeSecs: z.number().nullable(),
        rebootRequired: z.boolean().nullable(),
        updates: z
          .object({ lines: z.array(z.string()), writtenAt: z.number().nullable() })
          .nullable(),
      })
      .nullable(),
  }),
);
