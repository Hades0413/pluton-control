import { describe, expect, it } from 'vitest';
import { sectionAt } from './currentSection';

describe('the section being read', () => {
  it('is the last one whose heading has passed the line', () => {
    expect(sectionAt([-500, -20, 400], 100, false)).toBe(1);
    expect(sectionAt([200, 700], 100, false)).toBe(0);
  });

  it('is the last one at the end of the page', () => {
    expect(sectionAt([-500, 150, 400], 100, true)).toBe(2);
  });
});
