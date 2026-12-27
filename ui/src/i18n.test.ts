import { describe, expect, it } from 'vitest';
import en from './locales/en.json';
import es from './locales/es.json';

describe('translations', () => {
  it('English has the same keys as Spanish', () => {
    expect(Object.keys(en.app)).toEqual(Object.keys(es.app));
  });
});
