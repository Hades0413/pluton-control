import { describe, expect, it } from 'vitest';
import type { LocalRepo } from '../../bindings/LocalRepo';
import { groupRepos, parseName, totals } from './groups';

let made = 0;
const repo = (name: string, folder = `~/proyectos/${name}`, more: Partial<LocalRepo> = {}) => ({
  id: `r${made++}`,
  name,
  folder,
  group: null,
  branch: 'main',
  ahead: 0,
  behind: 0,
  changed: 0,
  conflicts: 0,
  github: null,
  problem: null,
  ...more,
});
const shape = (repos: LocalRepo[]) =>
  groupRepos(repos).map(({ name, repos: members }) => [
    name,
    members.map((each) => each.repo.name),
  ]);

describe('parseName', () => {
  it.each([
    ['aurora-backend', 'backend', 'aurora'],
    ['aurora_front', 'frontend', 'aurora'],
    ['aurora.movil', 'mobile', 'aurora'],
    ['aurora móvil', 'mobile', 'aurora'],
    ['AuroraApi', 'backend', 'Aurora'],
    ['auroraWeb', 'frontend', 'aurora'],
    ['AuroraIOS', 'mobile', 'Aurora'],
    ['AuroraiOS', 'mobile', 'Aurora'],
    ['aurora-mobile-app', 'mobile', 'aurora'],
    ['aurora-admin-web', 'admin', 'aurora'],
    ['api-pagos', 'backend', 'pagos'],
    ['back', 'backend', ''],
    ['notas', 'other', 'notas'],
    ['mi-tienda-devops', 'infra', 'mi tienda'],
    ['AuroraDB', 'data', 'Aurora'],
    ['webinar', 'other', 'webinar'],
  ])('%s', (name, role, stem) => {
    expect(parseName(name)).toEqual({ role, stem });
  });
});

describe('groupRepos', () => {
  it('joins the ones that share a name, ordered by role, and leaves the rest loose at the end', () => {
    expect(
      shape([
        repo('notas'),
        repo('aurora-movil'),
        repo('Aurora_Front'),
        repo('aurora-backend'),
        repo('tienda-web'),
      ]),
    ).toEqual([
      ['Aurora', ['aurora-backend', 'Aurora_Front', 'aurora-movil']],
      ['', ['notas', 'tienda-web']],
    ]);
  });

  it('includes the one with the bare name, but not two with no role', () => {
    expect(shape([repo('aurora'), repo('aurora-web')])).toEqual([
      ['Aurora', ['aurora-web', 'aurora']],
    ]);
    expect(shape([repo('notas', '~/a/notas'), repo('notas', '~/b/notas')])[0]![0]).toBe('');
  });

  it('uses the parent folder for repositories called only by their role', () => {
    expect(
      shape([
        repo('back', '~/proyectos/nube/back'),
        repo('front', '~/proyectos/nube/front'),
        repo('movil', '~/proyectos/nube/movil'),
      ]),
    ).toEqual([['Nube', ['back', 'front', 'movil']]]);
  });

  it('does not group by a generic folder, nor different names, nor a lonely one', () => {
    for (const folder of ['~', '~/repos', '~/proyectos', '~/src', '/srv/code']) {
      expect(shape([repo('back', `${folder}/back`), repo('front', `${folder}/front`)])[0]![0]).toBe(
        '',
      );
    }
    expect(
      shape([
        repo('tienda-web', '~/cosas/tienda-web'),
        repo('api-pagos', '~/cosas/api-pagos'),
      ])[0]![0],
    ).toBe('');
    expect(shape([repo('back', '~/proyectos/nube/back')])[0]![0]).toBe('');
  });

  it('does not mix folders with the same name', () => {
    expect(shape([repo('back', '~/uno/nube/back'), repo('front', '~/dos/nube/front')])[0]![0]).toBe(
      '',
    );
  });

  it('obeys what was chosen by hand', () => {
    expect(
      shape([
        repo('aurora-backend', '~/a', { group: '' }),
        repo('aurora-frontend'),
        repo('notas', '~/notas', { group: 'Aurora' }),
      ]),
    ).toEqual([
      ['Aurora', ['aurora-frontend', 'notas']],
      ['', ['aurora-backend']],
    ]);
    // Con el nombre de un grupo puesto a mano, los de ese nombre se suman.
    expect(shape([repo('notas', '~/n', { group: 'aurora' }), repo('aurora-web')])).toEqual([
      ['aurora', ['aurora-web', 'notas']],
    ]);
  });

  it('adds up what is pending', () => {
    const [group] = groupRepos([
      repo('a-web', '~/a', { changed: 2, ahead: 1 }),
      repo('a-api', '~/b', { changed: 1, behind: 3 }),
    ]);
    expect(totals(group!.repos)).toEqual({ changed: 3, ahead: 1, behind: 3 });
  });
});
