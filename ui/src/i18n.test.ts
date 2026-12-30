import { describe, expect, it } from 'vitest';
import type { AiStop } from './bindings/AiStop';
import type { FeatureErrorCode } from './bindings/FeatureErrorCode';
import en from './locales/en.json';
import es from './locales/es.json';
import { aiStopSchema, featureErrorCodeSchema } from './transport/feature-schemas';
import { errorCodeSchema } from './transport/schemas';

function keys(value: object, prefix = ''): string[] {
  return Object.entries(value as Record<string, unknown>).flatMap(([key, child]) =>
    typeof child === 'object' && child !== null
      ? keys(child, `${prefix}${key}.`)
      : [`${prefix}${key}`],
  );
}

describe('translations', () => {
  it('English has the same keys as Spanish', () => {
    expect(keys(en)).toEqual(keys(es));
  });

  it('every error code has a message', () => {
    for (const code of [...errorCodeSchema.options, 'contract', 'unknown']) {
      expect(Object.keys(es.errors)).toContain(code);
    }
  });

  it.each([es, en])('every feature error code and every stop reason says what to do', (texts) => {
    for (const code of featureErrorCodeSchema.options) {
      // Con más que un nombre: qué ha pasado y qué hacer.
      expect((texts.errors as Record<string, string>)[code]?.length ?? 0).toBeGreaterThan(20);
    }
    for (const stop of aiStopSchema.options) {
      expect((texts.assistant.stop as Record<string, string>)[stop]).toBeTruthy();
    }
  });
});

// Si el núcleo añade un código o un motivo y aquí falta, no compila.
const codes: Record<FeatureErrorCode, true> = Object.fromEntries(
  featureErrorCodeSchema.options.map((code) => [code, true]),
) as Record<(typeof featureErrorCodeSchema.options)[number], true>;
const stops: Record<AiStop, true> = Object.fromEntries(
  aiStopSchema.options.map((stop) => [stop, true]),
) as Record<(typeof aiStopSchema.options)[number], true>;
void codes;
void stops;
