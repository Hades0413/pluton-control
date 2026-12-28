import { describe, expect, it } from 'vitest';
import en from './locales/en.json';
import es from './locales/es.json';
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
});
