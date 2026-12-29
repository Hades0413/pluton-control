/**
 * La jerga de GitHub dicha en llano. El dato original no se pierde: está en el detalle. Lo que no se reconoce se deja
 * tal cual, sin adivinar.
 */
import type { TFunction } from 'i18next';
import type { Run } from '../../bindings/Run';
import { workflowName } from '../../format/format';

const ECOSYSTEMS: Record<string, string> = {
  npm_and_yarn: 'npm',
  cargo: 'Cargo',
  pip: 'Python',
  uv: 'Python',
  docker: 'Docker',
  docker_compose: 'Docker Compose',
  github_actions: 'GitHub Actions',
  go_modules: 'Go',
  maven: 'Maven',
  gradle: 'Gradle',
  composer: 'Composer',
  bundler: 'Ruby',
  nuget: 'NuGet',
};

/** «npm_and_yarn in /backend for glob - Update #3», como llama GitHub a las ejecuciones de Dependabot. */
const UPDATE = /^([a-z_]+) in (\/\S*)(?: for (.+?))?(?: - Update #\d+)?$/;

export interface UpdateRun {
  ecosystem: string;
  folder: string;
  /** `null` cuando actualiza un grupo entero. */
  packages: string | null;
}

export function parseUpdate(workflow: string): UpdateRun | null {
  const [, kind = '', folder = '', packages] = UPDATE.exec(workflow) ?? [];
  const ecosystem = ECOSYSTEMS[kind];
  if (ecosystem === undefined) {
    return null;
  }
  const clean = folder.replace(/^\/|\/?\.?$/g, '');
  return { ecosystem, folder: clean, packages: packages ?? null };
}

/** El nombre de un flujo para una persona. */
export function describeRun(workflow: string, t: TFunction): string {
  const update = parseUpdate(workflow);
  if (update) {
    const where =
      update.folder === '' ? t('jargon.root') : t('jargon.folder', { folder: update.folder });
    return update.packages === null
      ? t('jargon.updateAll', { ecosystem: update.ecosystem, where })
      : t('jargon.update', { packages: update.packages, ecosystem: update.ecosystem, where });
  }
  return workflow === 'pages-build-deployment' ? t('jargon.pages') : workflowName(workflow);
}

const EVENTS = [
  'push',
  'pull_request',
  'pull_request_target',
  'schedule',
  'workflow_dispatch',
  'workflow_run',
  'dynamic',
  'release',
  'merge_group',
] as const;

/** «al subir cambios», «programada»… */
export function describeEvent(event: string, t: TFunction): string {
  const known = EVENTS.find((each) => each === event);
  return known ? t(`jargon.event.${known}`) : t('jargon.event.other', { event });
}

/**
 * El contrato de «CI» no dice cuál es la rama principal, así que no se mira quién la lanzó: una ejecución normal de
 * `dependabot[bot]` tras una fusión es una rama principal rota y no puede quedar plegada.
 */
export function isDependabot({ branch, workflow }: Run): boolean {
  return branch.startsWith('dependabot/') || parseUpdate(workflow) !== null;
}
