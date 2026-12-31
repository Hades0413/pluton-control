/**
 * Qué repositorios van juntos («Aurora»: back, front y móvil) y qué papel tiene cada uno. Se deduce del nombre y de la
 * carpeta madre; lo elegido a mano manda. Ante la duda, sin grupo.
 */
import type { LocalRepo } from '../../bindings/LocalRepo';
import { fold } from '../../format/text';

/** En este orden se enseñan dentro de su grupo. */
export const ROLES = [
  'backend',
  'frontend',
  'mobile',
  'desktop',
  'admin',
  'data',
  'infra',
  'docs',
  'other',
] as const;
export type Role = (typeof ROLES)[number];

const WORDS: Record<Exclude<Role, 'other'>, string> = {
  backend: 'back backend api server servidor servicio service services bff',
  frontend: 'front frontend web webapp website ui client landing',
  mobile: 'mobile movil app android ios flutter reactnative',
  desktop: 'desktop escritorio',
  admin: 'admin panel backoffice dashboard',
  data: 'db database data datos bbdd',
  infra: 'infra infrastructure infraestructura deploy devops docker k8s terraform',
  docs: 'docs doc documentacion documentation wiki',
};
const ROLE_OF = new Map(
  Object.entries(WORDS).flatMap(([role, words]) =>
    words.split(' ').map((word) => [word, role as Role] as const),
  ),
);

/** Carpetas que solo dicen dónde se guarda el código: no son un proyecto. */
const GENERIC = new Set(
  'repos repo repositorios repositories proyectos projects project proyecto src code codigo dev git github gitlab work trabajo personal home documents documentos downloads descargas pruebas test tests tmp temp workspace apps sitios www varios otros clones sources fuentes'.split(
    ' ',
  ),
);

/** Sin mayúsculas, acentos ni separadores: «Aurora_X» y «aurora-x» son lo mismo. */
export const groupKey = (name: string): string => fold(name).replace(/[\s._-]+/g, '');

const capital = (name: string) => name.charAt(0).toLocaleUpperCase() + name.slice(1);

/** Las palabras del nombre, separadas por `-`, `_`, `.`, espacio o CamelCase, con dónde está cada una. */
function words(name: string) {
  const whole = name
    .replace(/iOS/g, 'Ios')
    .replace(/DevOps/g, 'Devops')
    .replace(/WebApp/g, 'Webapp')
    .replace(/React[-_ ]?Native/gi, 'Reactnative');
  const found = whole.matchAll(
    /\p{Lu}+(?!\p{Ll})[\p{N}]*|\p{Lu}?[\p{Ll}\p{M}\p{N}]+|[^\s._\-\p{Lu}]+/gu,
  );
  return {
    whole,
    list: [...found].map((each) => ({
      text: each[0],
      from: each.index,
      to: each.index + each[0].length,
    })),
  };
}

/** El papel y lo que queda del nombre al quitarlo: `aurora-mobile-app` es móvil de «aurora». */
export function parseName(name: string): { role: Role; stem: string } {
  const { whole, list } = words(name);
  const roleOf = (word: string) => ROLE_OF.get(fold(word));
  let first = 0;
  let last = list.length;
  let role: Role = 'other';
  while (last > first && roleOf(list[last - 1]!.text)) {
    last -= 1;
    role = roleOf(list[last]!.text)!;
  }
  if (role === 'other') {
    while (last > first && roleOf(list[first]!.text)) {
      role = roleOf(list[first]!.text)!;
      first += 1;
    }
  }
  const stem =
    last > first
      ? whole
          .slice(list[first]!.from, list[last - 1]!.to)
          .replace(/[._-]+/g, ' ')
          .trim()
      : '';
  return { role, stem };
}

/** La carpeta madre de `~/a/b/repo`: su ruta y su nombre; `null` si es genérica. */
function parent(folder: string): { path: string; name: string } | null {
  const parts = folder.split(/[/\\]+/).filter(Boolean);
  const name = parts.at(-2) ?? '';
  const key = groupKey(name);
  return key === '' ||
    name === '~' ||
    /^[a-z]:$/i.test(name) ||
    GENERIC.has(key) ||
    ROLE_OF.has(key)
    ? null
    : { path: parts.slice(0, -1).join('/'), name };
}

export interface Member {
  repo: LocalRepo;
  role: Role;
}

export interface Group {
  /** Para comparar y recordar; vacío en los sueltos. */
  key: string;
  /** Vacío en los sueltos. */
  name: string;
  repos: Member[];
}

/** Los grupos por nombre y, al final, los sueltos (si los hay). */
export function groupRepos(repos: readonly LocalRepo[]): Group[] {
  const parsed = repos.map((repo) => ({ repo, ...parseName(repo.name) }));
  // El nombre: lo comparten dos o más y al menos uno dice su papel.
  const stems = new Map<string, { count: number; roles: number }>();
  for (const { repo, role, stem } of parsed) {
    const key = groupKey(stem);
    if (key && repo.group !== '') {
      const seen = stems.get(key) ?? { count: 0, roles: 0 };
      stems.set(key, {
        count: seen.count + 1,
        roles: seen.roles + (role === 'other' ? 0 : 1),
      });
    }
  }
  const byHand = new Set(parsed.flatMap(({ repo }) => (repo.group ? [groupKey(repo.group)] : [])));
  const named = (stem: string) => {
    const key = groupKey(stem);
    const seen = stems.get(key);
    return Boolean(seen && seen.count > 1 && seen.roles > 0) || (key !== '' && byHand.has(key));
  };
  // La carpeta madre: solo para los de papel claro que no tienen otro nombre propio.
  const folderOf = ({ repo, role, stem }: (typeof parsed)[number]) => {
    const from =
      repo.group === null && role !== 'other' && !named(stem) ? parent(repo.folder) : null;
    const key = groupKey(stem);
    const folder = from ? groupKey(from.name) : '';
    return from && (key === '' || key.includes(folder) || folder.includes(key)) ? from : null;
  };
  const folders = new Map<string, number>();
  for (const each of parsed) {
    const from = folderOf(each);
    if (from) {
      folders.set(from.path, (folders.get(from.path) ?? 0) + 1);
    }
  }

  const groups = new Map<string, Group>();
  const loose: Member[] = [];
  const hand = new Set<string>();
  for (const each of parsed) {
    const { repo, role, stem } = each;
    const from = folderOf(each);
    const name =
      repo.group ??
      (named(stem) ? capital(stem) : from && folders.get(from.path)! > 1 ? capital(from.name) : '');
    const key = groupKey(name);
    if (!key) {
      loose.push({ repo, role });
      continue;
    }
    const group = groups.get(key) ?? { key, name, repos: [] };
    // El nombre escrito a mano es el que se enseña.
    if (repo.group && !hand.has(key)) {
      group.name = repo.group;
      hand.add(key);
    }
    group.repos.push({ repo, role });
    groups.set(key, group);
  }
  const order = (a: Member, b: Member) =>
    ROLES.indexOf(a.role) - ROLES.indexOf(b.role) || a.repo.name.localeCompare(b.repo.name);
  const sorted = [...groups.values()].sort((a, b) => a.name.localeCompare(b.name));
  for (const group of sorted) {
    group.repos.sort(order);
  }
  return loose.length > 0
    ? [
        ...sorted,
        { key: '', name: '', repos: loose.sort((a, b) => a.repo.name.localeCompare(b.repo.name)) },
      ]
    : sorted;
}

export interface Totals {
  changed: number;
  ahead: number;
  behind: number;
}

export function totals(members: readonly Member[]): Totals {
  return members.reduce(
    (sum, { repo }) => ({
      changed: sum.changed + repo.changed,
      ahead: sum.ahead + repo.ahead,
      behind: sum.behind + repo.behind,
    }),
    { changed: 0, ahead: 0, behind: 0 },
  );
}
