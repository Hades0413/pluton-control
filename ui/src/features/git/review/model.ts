/** Cómo se agrupa lo encontrado y con qué orden se actualiza cada paquete. */
import type { GitFinding } from '../../../bindings/GitFinding';
import type { GitFindingKind } from '../../../bindings/GitFindingKind';
import type { GitVulnerability } from '../../../bindings/GitVulnerability';
import type { Severity } from '../../../bindings/Severity';

/** En qué parte de la revisión se cuenta cada cosa: antes de subir, lo ya subido, el código o los flujos. */
const PUBLISHED: readonly GitFindingKind[] = ['leakedSecret', 'leakedFile'];
const WORKFLOWS: readonly GitFindingKind[] = [
  'untrustedCode',
  'broadPermissions',
  'unpinnedAction',
  'scriptInjection',
];
export type Area = 'before' | 'published' | 'code' | 'workflows';
export const areaOf = ({ kind }: Pick<GitFinding, 'kind'>): Area =>
  BEFORE_PUSH.includes(kind)
    ? 'before'
    : PUBLISHED.includes(kind)
      ? 'published'
      : WORKFLOWS.includes(kind)
        ? 'workflows'
        : 'code';

const BEFORE_PUSH: readonly GitFindingKind[] = ['secret', 'sensitiveFile'];
export const isBlocker = ({ kind }: GitFinding) => BEFORE_PUSH.includes(kind);

export interface Card {
  kind: GitFindingKind;
  /** Ya no está en la carpeta: los pasos son otros. */
  onlyHistory: boolean;
  severity: Severity;
  places: GitFinding[];
}

/** Una tarjeta por tipo: el porqué y los pasos se dicen una vez, con todos sus sitios debajo. */
export function cards(findings: readonly GitFinding[]): Card[] {
  const byKey = new Map<string, Card>();
  for (const finding of findings) {
    const { kind, onlyHistory, severity } = finding;
    const key = `${kind} ${onlyHistory}`;
    const card = byKey.get(key);
    if (card) {
      card.places.push(finding);
    } else {
      byKey.set(key, { kind, onlyHistory, severity, places: [finding] });
    }
  }
  return [...byKey.values()];
}

export interface Affected {
  key: string;
  package: string;
  version: string;
  /** La versión que lo arregla todo; `null` si algún aviso aún no tiene arreglo. */
  fixed: string | null;
  malware: boolean;
  advisories: GitVulnerability[];
}

const newest = (a: string, b: string) => (a.localeCompare(b, 'en', { numeric: true }) < 0 ? b : a);

export function byPackage(vulnerabilities: readonly GitVulnerability[]): Affected[] {
  const byKey = new Map<string, Affected>();
  for (const each of vulnerabilities) {
    const key = `${each.ecosystem} ${each.package} ${each.version}`;
    const found = byKey.get(key);
    if (found) {
      found.advisories.push(each);
      found.malware ||= each.malware;
      found.fixed =
        found.fixed === null || each.fixed === null ? null : newest(found.fixed, each.fixed);
    } else {
      const { package: name, version, fixed, malware } = each;
      byKey.set(key, { key, package: name, version, fixed, malware, advisories: [each] });
    }
  }
  return [...byKey.values()];
}

/** El nombre y la versión salen de un archivo ajeno y la orden acaba en una terminal: solo caracteres inofensivos. */
const NAME = /^[@A-Za-z0-9_][@A-Za-z0-9._/-]*$/;
const VERSION = /^[A-Za-z0-9][A-Za-z0-9.+_-]*$/;

export interface Update {
  command: string;
  /** Carpeta donde ejecutarla; vacía si es la del repositorio. */
  folder: string;
}

function command(ecosystem: string, file: string, name: string, fixed: string): string {
  switch (ecosystem) {
    case 'rust':
      return `cargo update -p ${name}`;
    case 'npm':
      if (file === 'pnpm-lock.yaml') {
        return `pnpm update ${name}`;
      }
      if (file === 'yarn.lock') {
        return `yarn upgrade ${name}`;
      }
      return file.startsWith('bun.') ? `bun update ${name}` : `npm update ${name}`;
    case 'pip':
      if (file === 'uv.lock') {
        return `uv lock --upgrade-package ${name}`;
      }
      if (file === 'poetry.lock') {
        return `poetry update ${name}`;
      }
      return file === 'Pipfile.lock'
        ? `pipenv update ${name}`
        : `pip install --upgrade ${name}==${fixed}`;
    case 'go':
      return `go get ${name}@${fixed.startsWith('v') ? fixed : `v${fixed}`}`;
    case 'composer':
      return `composer update ${name}`;
    case 'rubygems':
      return `bundle update ${name}`;
    case 'pub':
      return `dart pub upgrade ${name}`;
    default:
      return `dotnet add package ${name} --version ${fixed}`;
  }
}

/** Vacío si aún no hay arreglo, si el paquete es dañino o si algo no parece un nombre de verdad. */
export function updates({ package: name, fixed, malware, advisories }: Affected): Update[] {
  if (malware || fixed === null || !NAME.test(name) || !VERSION.test(fixed)) {
    return [];
  }
  const found = new Map<string, Update>();
  for (const { ecosystem, paths } of advisories) {
    for (const path of paths) {
      const at = path.lastIndexOf('/');
      const folder = at < 0 ? '' : path.slice(0, at);
      const text = command(ecosystem, path.slice(at + 1), name, fixed);
      found.set(`${folder} ${text}`, { command: text, folder });
    }
  }
  return [...found.values()];
}
