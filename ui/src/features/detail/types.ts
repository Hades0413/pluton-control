/**
 * El contrato del panel de detalle: lo que la interfaz necesita de cada cosa, y nada más. **Pendiente de conectar**:
 * el adaptador implementa `DetailSource` sobre las órdenes del núcleo y lo pone en `DetailSourceContext`. Mientras no
 * lo haya, el panel enseña lo que ya trae el elemento de «Hoy».
 *
 * Todo texto es de terceros y se pinta como texto. Un campo que GitHub no dé va a `null`.
 */
import type { RepoRef } from '../../bindings/RepoRef';
import type { RunStatus } from '../../bindings/RunStatus';

export interface NumberRef {
  repo: RepoRef;
  number: number;
}

export interface DependencyAlertDetail {
  packageName: string;
  /** «npm», «cargo», «pip»… */
  ecosystem: string;
  /** Tal cual lo da GitHub: «< 1.2.3», «>= 2.0.0, < 2.4.1». */
  vulnerableRange: string;
  /** `null`: todavía no hay versión corregida. */
  patchedVersion: string | null;
  manifestPath: string;
  cve: string | null;
  ghsa: string | null;
  /** De 0 a 10. */
  cvss: number | null;
  description: string;
}

export interface SecretLocation {
  path: string;
  line: number | null;
  commit: string | null;
}

/** No tiene campo para el valor del secreto, a propósito: el adaptador no debe traerlo a la ventana. */
export interface SecretDetail {
  secretType: string;
  locations: SecretLocation[];
  /** Hay más ubicaciones de las que se enseñan. */
  moreLocations: boolean;
}

export interface PullRequestCheck {
  name: string;
  status: RunStatus;
}

export interface PullRequestDetail {
  author: string;
  draft: boolean;
  headBranch: string;
  baseBranch: string;
  description: string;
  additions: number;
  deletions: number;
  changedFiles: number;
  /** Puede venir recortada: `changedFiles` dice cuántos hay. */
  files: { path: string; additions: number; deletions: number }[];
  checks: PullRequestCheck[];
}

/**
 * La CI rota no tiene contenido propio: el panel reutiliza `RunPanel`, que mira la ejecución por `repoId` y `runId`
 * con `Transport.watchRun` y pide registros con `Transport.stepLog`.
 */
export type CiTarget = { repoId: string; runId: string };

/** «Sin permiso» y «ya no existe» son respuestas, no fallos. Un fallo rechaza la promesa con `TransportError`. */
export type DetailResult<T> =
  { state: 'ready'; data: T } | { state: 'noPermission' } | { state: 'gone' };

export interface DetailSource {
  dependencyAlert(ref: NumberRef): Promise<DetailResult<DependencyAlertDetail>>;
  secret(ref: NumberRef): Promise<DetailResult<SecretDetail>>;
  pullRequest(ref: NumberRef): Promise<DetailResult<PullRequestDetail>>;
}
