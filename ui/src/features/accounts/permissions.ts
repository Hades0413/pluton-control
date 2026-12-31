import type { Resource } from '../../bindings/Resource';

/** Los permisos del token clásico, con su nombre en GitHub: uno solo vale para leer, para actuar y para todas las cuentas. */
export const SCOPES = ['repo', 'workflow', 'read:org'] as const;

/** Crear el token clásico con esos permisos ya marcados. */
export const NEW_TOKEN_URL = `https://github.com/settings/tokens/new?description=Pluton%20Control&scopes=${SCOPES.join(',')}`;

/** Los de lectura de un token *fine-grained*, para quien prefiera que la aplicación solo mire. */
export const PERMISSIONS = [
  'Metadata',
  'Actions',
  'Contents',
  'Pull requests',
  'Deployments',
  'Dependabot alerts',
  'Secret scanning alerts',
] as const;

export const READ_ONLY_TOKEN_URL = 'https://github.com/settings/personal-access-tokens/new';

export const RESOURCES: readonly Resource[] = [
  'repos',
  'dependabotAlerts',
  'secretAlerts',
  'pullRequests',
  'runs',
  'deployments',
];
