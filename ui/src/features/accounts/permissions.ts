import type { Resource } from '../../bindings/Resource';

/** Los permisos de lectura de cada token (especificación, sección 10). Los nombres son los de GitHub. */
export const PERMISSIONS = [
  'Metadata',
  'Actions',
  'Contents',
  'Pull requests',
  'Deployments',
  'Dependabot alerts',
  'Secret scanning alerts',
] as const;

export const NEW_TOKEN_URL = 'https://github.com/settings/personal-access-tokens/new';

export const RESOURCES: readonly Resource[] = [
  'repos',
  'dependabotAlerts',
  'secretAlerts',
  'pullRequests',
  'runs',
  'deployments',
];
