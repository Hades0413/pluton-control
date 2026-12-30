/** «Git local»: los repositorios de este equipo. Forma parte de `Transport`. */
import type { Blame } from '../bindings/Blame';
import type { CloneOutcome } from '../bindings/CloneOutcome';
import type { ConflictFile } from '../bindings/ConflictFile';
import type { FoundRepos } from '../bindings/FoundRepos';
import type { GitAction } from '../bindings/GitAction';
import type { GitArea } from '../bindings/GitArea';
import type { GitCompare } from '../bindings/GitCompare';
import type { GitDependencyReport } from '../bindings/GitDependencyReport';
import type { GitOutcome } from '../bindings/GitOutcome';
import type { GitReview } from '../bindings/GitReview';
import type { GitReviewScope } from '../bindings/GitReviewScope';
import type { LocalCommitDetail } from '../bindings/LocalCommitDetail';
import type { LocalFileDiff } from '../bindings/LocalFileDiff';
import type { LocalHistory } from '../bindings/LocalHistory';
import type { LocalRepo } from '../bindings/LocalRepo';
import type { LocalRepos } from '../bindings/LocalRepos';
import type { LostCommits } from '../bindings/LostCommits';
import type { MergePreview } from '../bindings/MergePreview';
import type { RebasePlan } from '../bindings/RebasePlan';

export interface GitTransport {
  localRepos(): Promise<LocalRepos>;
  /** Abre el selector de carpetas del sistema y busca repositorios en la elegida. */
  findLocalRepos(): Promise<FoundRepos>;
  /** Solo vale lo que devolvió la última búsqueda. */
  addLocalRepos(ids: string[]): Promise<LocalRepos>;
  /** Lo quita de la lista; en el disco no toca nada. */
  removeLocalRepo(id: string): Promise<LocalRepos>;
  /** Clona uno de los repositorios de GitHub que ya se ven, en la carpeta que se elija. */
  cloneRepo(repoId: string, ssh: boolean): Promise<CloneOutcome>;
  gitState(id: string): Promise<GitOutcome>;
  /** `path`: solo los commits que tocaron ese archivo. */
  localHistory(id: string, limit: number, path: string | null): Promise<LocalHistory>;
  localCommit(id: string, sha: string): Promise<LocalCommitDetail>;
  localDiff(id: string, area: GitArea, path: string): Promise<LocalFileDiff>;
  blame(id: string, path: string): Promise<Blame>;
  /** Los commits por encima de `base`, para ordenarlos a mano. */
  rebasePlan(id: string, base: string): Promise<RebasePlan>;
  conflictFile(id: string, path: string): Promise<ConflictFile>;
  /** Qué pasaría al mezclar esa rama (local o `origin/rama`) en la actual. No toca nada. */
  mergePreview(id: string, branch: string): Promise<MergePreview>;
  /** Dos commits, o uno con lo que hay ahora en la carpeta (`to` null). */
  compareCommits(id: string, from: string, to: string | null): Promise<GitCompare>;
  lostCommits(id: string): Promise<LostCommits>;
  /** Pide dónde y crea otra carpeta de trabajo con esa rama local. Cerrar el selector responde `cancelled`. */
  addWorktree(id: string, branch: string): Promise<GitOutcome>;
  /** Añade esa carpeta de trabajo a la lista (si no estaba) y devuelve su repositorio. */
  openWorktree(id: string, worktree: string): Promise<LocalRepo>;
  /** Claves, archivos y flujos de riesgo. Se mira en este equipo, sin red. */
  reviewRepo(id: string, scope: GitReviewScope): Promise<GitReview>;
  /** Pregunta a la base pública de GitHub, sin token, por las versiones de las dependencias. Solo a petición. */
  checkDependencies(id: string): Promise<GitDependencyReport>;
  gitAct(id: string, action: GitAction): Promise<GitOutcome>;
  /** Corta la acción en marcha con el remoto. */
  cancelGit(id: string): Promise<void>;
  openLocalFolder(id: string): Promise<void>;
}
