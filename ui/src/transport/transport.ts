import { createContext, use } from 'react';
import type { ExtrasTransport } from './extras';
import type { DownloadProgress } from '../bindings/DownloadProgress';
import type { SyncActivity } from '../bindings/SyncActivity';
import type { SyncRequest } from '../bindings/SyncRequest';
import type { UpdateInstall } from '../bindings/UpdateInstall';
import type { AiModel } from '../bindings/AiModel';
import type { AiPreview } from '../bindings/AiPreview';
import type { AiSubject } from '../bindings/AiSubject';
import type { AiUpdate } from '../bindings/AiUpdate';
import type { Assistant } from '../bindings/Assistant';
import type { DeviceCode } from '../bindings/DeviceCode';
import type { FeatureErrorCode } from '../bindings/FeatureErrorCode';
import type { GitHubInstallation } from '../bindings/GitHubInstallation';
import type { NoteSettings } from '../bindings/NoteSettings';
import type { RepoSharing } from '../bindings/RepoSharing';
import type { WrittenNote } from '../bindings/WrittenNote';
import type { BranchGraph } from '../bindings/BranchGraph';
import type { CommitDetail } from '../bindings/CommitDetail';
import type { PullsReport } from '../bindings/PullsReport';
import type { RepoOverview } from '../bindings/RepoOverview';
import type { RunHistory } from '../bindings/RunHistory';
import type { WorkflowFile } from '../bindings/WorkflowFile';
import type { AccountsReport } from '../bindings/AccountsReport';
import type { AppInfo } from '../bindings/AppInfo';
import type { AppStatus } from '../bindings/AppStatus';
import type { CiReport } from '../bindings/CiReport';
import type { ConnectedAccount } from '../bindings/ConnectedAccount';
import type { DataStatus } from '../bindings/DataStatus';
import type { DependencyAlertDetail } from '../bindings/DependencyAlertDetail';
import type { ErrorCode } from '../bindings/ErrorCode';
import type { Fonts } from '../bindings/Fonts';
import type { Label } from '../bindings/Label';
import type { Postpone } from '../bindings/Postpone';
import type { PreferenceChange } from '../bindings/PreferenceChange';
import type { Scope } from '../bindings/Scope';
import type { PullRequestDetail } from '../bindings/PullRequestDetail';
import type { RemovedAccount } from '../bindings/RemovedAccount';
import type { ReposReport } from '../bindings/ReposReport';
import type { RunUpdate } from '../bindings/RunUpdate';
import type { SecretAlertDetail } from '../bindings/SecretAlertDetail';
import type { SecretCode } from '../bindings/SecretCode';
import type { Settings } from '../bindings/Settings';
import type { StepLog } from '../bindings/StepLog';
import type { TodayReport } from '../bindings/TodayReport';
import type { UpdateStatus } from '../bindings/UpdateStatus';
import type { GitHubApp } from '../bindings/GitHubApp';
import type { GitTransport } from './git';
import type { PlanningTransport } from './planning';
import type { RemoteTransport } from './remote';

export interface RunRef {
  repoId: string;
  runId: string;
}

export interface StepRef extends RunRef {
  jobId: string;
  step: number;
}

/** Única puerta de la interfaz hacia el núcleo (ADR-0001). Todo rechazo es un `TransportError`. */
export interface Transport
  extends ExtrasTransport, GitTransport, PlanningTransport, RemoteTransport {
  appInfo(): Promise<AppInfo>;
  appStatus(): Promise<AppStatus>;
  today(): Promise<TodayReport>;
  repos(): Promise<ReposReport>;
  ci(): Promise<CiReport>;
  dataStatus(): Promise<DataStatus>;
  accounts(): Promise<AccountsReport>;
  /** El token solo se entrega: quien llama no lo guarda en estado, caché ni almacenamiento. */
  connectAccount(owner: string, token: string): Promise<ConnectedAccount>;
  disconnectAccount(accountId: string): Promise<RemovedAccount>;
  stepLog(step: StepRef): Promise<StepLog>;
  /** Devuelve con qué dejar de mirar. */
  watchRun(
    run: RunRef,
    onUpdate: (update: RunUpdate) => void,
    onError: (error: TransportError) => void,
  ): () => void;
  /** Detalle bajo demanda; `number` es el de la alerta o el PR en su repositorio. */
  dependencyAlert(repoId: string, number: number): Promise<DependencyAlertDetail>;
  secretAlert(repoId: string, number: number): Promise<SecretAlertDetail>;
  /** El código de una ubicación del secreto, ya tapado en Rust; `expand` pide más líneas. */
  secretCode(repoId: string, number: number, location: number, expand: number): Promise<SecretCode>;
  pullRequest(repoId: string, number: number): Promise<PullRequestDetail>;
  /** El flujo en el commit de la ejecución, ya tapado; `path` solo puede ser uno de sus `paths`. */
  workflowFile(run: RunRef, path?: string): Promise<WorkflowFile>;
  /** Las últimas ejecuciones del mismo flujo y rama. */
  runHistory(run: RunRef): Promise<RunHistory>;
  /** Solo al pedirlo: ramas y commits recientes. */
  branchGraph(repoId: string): Promise<BranchGraph>;
  /** Solo al abrir un cambio: mensaje, archivos y diferencias ya tapadas. `sha` completo. */
  commit(repoId: string, sha: string): Promise<CommitDetail>;
  /** Todos los PR abiertos que hay en caché, sin pedir nada a GitHub. */
  pulls(): Promise<PullsReport>;
  /** Solo al abrir la ficha de un repositorio. */
  repoOverview(repoId: string): Promise<RepoOverview>;
  /** Sin `force` pregunta como mucho una vez al día; no descarga ni instala nada. */
  checkUpdate(force: boolean): Promise<UpdateStatus>;
  /** Si llega demasiado seguido, el núcleo lo ignora y lo dice. */
  syncNow(): Promise<SyncRequest>;
  syncActivity(): Promise<SyncActivity>;
  /** Ha empezado o acabado una sincronización. Devuelve con qué darse de baja. */
  onSyncChanged(listener: () => void): () => void;
  updateInstall(): Promise<UpdateInstall>;
  /** Solo a petición de la persona: baja el paquete oficial y lo comprueba. */
  downloadUpdate(onProgress: (progress: DownloadProgress) => void): Promise<UpdateInstall>;
  cancelUpdateDownload(): Promise<void>;
  /** Lo abre con el instalador del sistema, que es quien pide la contraseña. */
  openUpdate(): Promise<void>;
  openLink(url: string): Promise<void>;
  settings(): Promise<Settings>;
  /** Cambia una sola preferencia; devuelve cómo quedan los ajustes. */
  setPreference(change: PreferenceChange): Promise<Settings>;
  resetPreferences(): Promise<Settings>;
  setAutostart(enabled: boolean, hidden: boolean): Promise<Settings>;
  fonts(): Promise<Fonts>;
  /** Solo en este equipo: GitHub no se entera. Devuelve cuántos se han apartado. */
  postpone(keys: string[], how: Postpone): Promise<number>;
  restore(keys: string[]): Promise<void>;
  /** Escriben `labels.toml`; devuelven cómo quedan los ajustes. */
  setExclusion(target: Scope, excluded: boolean): Promise<Settings>;
  setLabels(target: Scope, labels: Label[]): Promise<Settings>;
  /** Se ha pulsado un aviso: abrir «Hoy», en `key` si era de un solo elemento. */
  onOpenToday(listener: (key: string | null) => void): () => void;
  /** La ventana lleva un rato oculta: si no hay nada a medias, puede soltarse. Devuelve con qué darse de baja. */
  onReleaseAsked(listener: () => void): () => void;
  /** Cierra la ventana oculta para liberar memoria; `state` vuelve al abrirla. `false` si no se ha podido. */
  releaseWindow(state: string): Promise<boolean>;
  /** Avisa sin datos: hay que volver a pedir lo que se muestre. Devuelve con qué darse de baja. */
  onDataChanged(listener: () => void): () => void;

  // Asistente de solo lectura. Nada se llama solo: cada envío nace de una acción de la persona.
  assistant(): Promise<Assistant>;
  /**
   * La clave solo se entrega, como el token: no se guarda en estado, caché ni almacenamiento. `origin` es el destino
   * que se está enseñando: si la configuración cambió, falla con `aiStale`.
   */
  setAiKey(key: string, origin: string): Promise<void>;
  deleteAiKey(): Promise<void>;
  aiModels(): Promise<AiModel[]>;
  aiSharing(): Promise<RepoSharing[]>;
  setAiIncluded(repoId: string, included: boolean): Promise<void>;
  /** La vista previa: exactamente lo que se enviaría. No envía nada. */
  prepareAi(subject: AiSubject, question: string | null, followUp: boolean): Promise<AiPreview>;
  /** `accepted`: la persona ha visto la vista previa. El texto llega por `onUpdate` y es texto plano. */
  sendAi(id: number, accepted: boolean, onUpdate: (update: AiUpdate) => void): Promise<void>;
  stopAi(): Promise<void>;
  /** Olvida la conversación, que solo está en memoria. */
  resetAi(): Promise<void>;

  noteSettings(): Promise<NoteSettings>;
  writeNote(): Promise<WrittenNote>;

  githubApp(): Promise<GitHubApp>;
  /** Devuelve el código que la persona escribe en GitHub. */
  startGithubLogin(): Promise<DeviceCode>;
  /** Acaba cuando GitHub autoriza, caduca, se deniega o se cancela. */
  waitGithubLogin(): Promise<void>;
  cancelGithubLogin(): Promise<void>;
  githubInstallations(): Promise<GitHubInstallation[]>;
  connectWithGithub(owner: string): Promise<ConnectedAccount>;
  signOutGithub(): Promise<void>;
}

/** `contract`: la respuesta no cumple el contrato. `unknown`: un fallo sin código. */
export type TransportErrorCode = ErrorCode | FeatureErrorCode | 'contract' | 'unknown';

/** Solo lleva un código: nunca el texto del fallo, que podría repetir datos. */
export class TransportError extends Error {
  readonly code: TransportErrorCode;

  constructor(code: TransportErrorCode) {
    super(code);
    this.name = 'TransportError';
    this.code = code;
  }
}

export function errorCode(error: unknown): TransportErrorCode {
  return error instanceof TransportError ? error.code : 'unknown';
}

export const TransportContext = createContext<Transport | null>(null);

export function useTransport(): Transport {
  const transport = use(TransportContext);
  if (!transport) {
    throw new Error('TransportContext is not provided');
  }
  return transport;
}
