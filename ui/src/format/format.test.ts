import { describe, expect, it } from 'vitest';
import { dateTime, duration, relativeTime, shortDate, workflowName } from './format';

const NOW = 1_000_000_000_000;
const now = NOW / 1000;

describe('format', () => {
  it('says how old something is', () => {
    expect(relativeTime(now - 10, NOW, 'es')).toBe('ahora');
    expect(relativeTime(now - 180, NOW, 'es')).toBe('hace 3 minutos');
    expect(relativeTime(now - 2 * 3600, NOW, 'en')).toBe('2 hours ago');
    expect(relativeTime(now - 3 * 86400, NOW, 'es')).toBe('hace 3 días');
    expect(relativeTime(now + 2 * 86400, NOW, 'en')).toBe('in 2 days');
  });

  it('always says the number, and shortens dates', () => {
    expect(relativeTime(now - 86400, NOW, 'es')).toBe('hace 1 día');
    expect(relativeTime(now - 40 * 86400, NOW, 'es')).toBe('hace 1 mes');
    expect(relativeTime(now - 400 * 86400, NOW, 'en')).toBe('1 year ago');
    expect(shortDate(now, NOW, 'es')).not.toContain('2001');
    expect(shortDate(now - 400 * 86400, NOW, 'es')).toContain('2000');
  });

  it('writes durations with two units at most', () => {
    expect(duration(45, 'es')).toBe('45 s');
    expect(duration(200, 'es')).toBe('3 min 20 s');
    expect(duration(3900, 'en')).toBe('1 hr 5 min');
    expect(duration(-5, 'en')).toBe('0 sec');
  });

  it('writes a date in the language', () => {
    expect(dateTime(now, 'es')).toContain('2001');
  });
});

it('shows only the file of a workflow named after its path', () => {
  expect(workflowName('.github/workflows/ci.yml')).toBe('ci.yml');
  expect(workflowName('CI / build.yml')).toBe('CI / build.yml');
});
