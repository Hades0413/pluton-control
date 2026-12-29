import { beforeAll, describe, expect, it } from 'vitest';
import type { Run } from '../../bindings/Run';
import { i18n, setLanguage } from '../../i18n';
import { describeEvent, describeRun, isDependabot, parseUpdate } from './jargon';

beforeAll(() => setLanguage('es'));
const t = i18n.t.bind(i18n);

const run = (values: Partial<Run>) =>
  ({
    actor: 'example-dev',
    branch: 'main',
    workflow: '.github/workflows/ci.yml',
    ...values,
  }) as Run;

describe('the jargon of GitHub', () => {
  it.each([
    [
      'npm_and_yarn in /. for minimatch - Update #1234',
      'Actualizar minimatch (npm, carpeta principal)',
    ],
    ['cargo in / for tokio, serde', 'Actualizar tokio, serde (Cargo, carpeta principal)'],
    ['pip in /tools/scripts for requests', 'Actualizar requests (Python, carpeta tools/scripts)'],
    [
      'github_actions in /. - Update #9',
      'Actualizar dependencias (GitHub Actions, carpeta principal)',
    ],
    ['pages-build-deployment', 'Publicar el sitio web'],
  ])('reads %s', (raw, plain) => {
    expect(describeRun(raw, t)).toBe(plain);
  });

  it('leaves what it does not know as it is', () => {
    expect(parseUpdate('rust in /src for x')).toBeNull();
    expect(describeRun('build and test', t)).toBe('build and test');
    expect(describeEvent('page_build', t)).toBe('por «page_build»');
    expect(describeEvent('schedule', t)).toBe('programada');
  });

  it('does not hide a broken main branch just because Dependabot launched it', () => {
    expect(isDependabot(run({ actor: 'dependabot[bot]' }))).toBe(false);
    expect(isDependabot(run({ actor: 'dependabot[bot]', workflow: 'cargo in / for x' }))).toBe(
      true,
    );
  });

  it('knows a Dependabot run by its branch or its name', () => {
    expect(isDependabot(run({ branch: 'dependabot/npm/x' }))).toBe(true);
    expect(isDependabot(run({ workflow: 'cargo in / for x' }))).toBe(true);
    expect(isDependabot(run({}))).toBe(false);
  });
});
