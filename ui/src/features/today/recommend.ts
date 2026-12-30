/**
 * «¿Qué hago primero?»: reglas fijas sobre lo que ya hay, sin puntuaciones. El orden es el de la bandeja del núcleo,
 * con dos añadidos: un token rechazado va delante (sin él nada se actualiza) y los repositorios sin Dependabot, detrás
 * de lo que ya se sabe que está mal.
 */
import type { InboxItem } from '../../bindings/InboxItem';
import type { Priority } from '../../bindings/Priority';
import type { RepoReport } from '../../bindings/RepoReport';
import { isAppKey } from '../detail/appKey';

export const ACTION_ORDER = [
  'tokenRejected',
  'secrets',
  'critical',
  'brokenCi',
  'deployment',
  'token',
  'expiry',
  'high',
  'dependabot',
  'greenPr',
] as const;
export type ActionKind = (typeof ACTION_ORDER)[number];

export interface ActionRepo {
  owner: string;
  name: string;
  count: number;
}

export interface Action {
  kind: ActionKind;
  /** Cuántas cosas son: claves, alertas, flujos, repositorios sin vigilar… */
  count: number;
  /** Dónde, con el repositorio que más acumula primero. Vacío en los avisos de token y en las caducidades. */
  repos: ActionRepo[];
  /** El elemento de «Hoy» por el que se empieza; `null` si se resuelve en «Repos». */
  first: InboxItem | null;
  priority: Priority | null;
  /** Todas las claves son de las que identifican una app: se pide comprobarlas, no revocarlas. */
  appKeys?: boolean;
}

const PRIORITY_OF: Record<
  Exclude<ActionKind, 'dependabot' | 'tokenRejected' | 'token' | 'expiry'>,
  Priority
> = {
  secrets: 'leakedSecret',
  critical: 'criticalAlert',
  brokenCi: 'brokenDefaultBranch',
  deployment: 'failedDeployment',
  high: 'highAlert',
  greenPr: 'greenPullRequest',
};

function kindOf(item: InboxItem): ActionKind {
  switch (item.kind) {
    case 'leakedSecret':
      return 'secrets';
    case 'dependencyAlert':
      return item.severity === 'critical' ? 'critical' : 'high';
    case 'brokenDefaultBranch':
      return 'brokenCi';
    case 'failedDeployment':
      return 'deployment';
    case 'greenPullRequest':
      return 'greenPr';
    case 'token':
      return item.issue.kind === 'rejected' ? 'tokenRejected' : 'token';
    case 'expiration':
      return 'expiry';
  }
}

function byRepo(found: ReadonlyMap<string, ActionRepo>): ActionRepo[] {
  return [...found.values()].sort((a, b) => b.count - a.count);
}

/** Todas las que tocan, en orden; la pantalla enseña las tres primeras. */
export function recommend(items: readonly InboxItem[], repos: readonly RepoReport[]): Action[] {
  const found = new Map<
    ActionKind,
    { first: InboxItem; count: number; repos: Map<string, ActionRepo> }
  >();
  for (const item of items) {
    const kind = kindOf(item);
    const entry = found.get(kind) ?? {
      first: item,
      count: 0,
      repos: new Map<string, ActionRepo>(),
    };
    entry.count += 1;
    if ('repo' in item) {
      const { id, owner, name } = item.repo;
      const repo = entry.repos.get(id) ?? { owner, name, count: 0 };
      repo.count += 1;
      entry.repos.set(id, repo);
    }
    found.set(kind, entry);
  }
  // Los archivados no se tocan: no se pide activar nada en ellos.
  const unwatched = repos.filter(
    ({ repo, health }) => !repo.archived && health.dependabot.state === 'unavailable',
  );
  return ACTION_ORDER.flatMap((kind): Action[] => {
    if (kind === 'dependabot') {
      return unwatched.length === 0
        ? []
        : [
            {
              kind,
              count: unwatched.length,
              repos: unwatched.map(({ repo }) => ({
                owner: repo.owner,
                name: repo.name,
                count: 1,
              })),
              first: null,
              priority: null,
            },
          ];
    }
    const entry = found.get(kind);
    return entry
      ? [
          {
            kind,
            count: entry.count,
            repos: byRepo(entry.repos),
            first: entry.first,
            ...(kind === 'secrets' &&
            items.every(
              (item) => item.kind !== 'leakedSecret' || isAppKey(item.secretType, item.path),
            )
              ? { appKeys: true }
              : {}),
            priority:
              kind === 'token' || kind === 'tokenRejected' || kind === 'expiry'
                ? 'token'
                : PRIORITY_OF[kind],
          },
        ]
      : [];
  });
}
