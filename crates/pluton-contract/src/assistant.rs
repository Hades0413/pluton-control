//! El asistente de solo lectura y la nota semanal. Ningún DTO lleva la clave.

use pluton_application::{
    AiAnswer, AssistantStatus, DeviceCode, InstallationAccess, PreparedRequest, RepoSharing,
    SessionState, Subject, WrittenNote,
};
use pluton_domain::ai::{AiModel, AiProviderKind, AiRole, AiStop};
use pluton_domain::id::{JobId, RepoId, RunId};
use pluton_domain::note::NoteSettings;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::account::OwnerTypeDto;
use crate::app::ErrorCodeDto;
use crate::repo::VisibilityDto;

/// Códigos propios del asistente, la nota y «Conectar con GitHub»; los comunes siguen en `ErrorCode`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "FeatureErrorCode")]
pub enum FeatureErrorCodeDto {
    AiDisabled,
    /// Sin dirección válida o sin modelo elegido.
    AiNotConfigured,
    AiNoKey,
    AiKeyRejected,
    AiForbidden,
    AiRejected,
    /// Sin saldo o limitado por el proveedor.
    AiQuota,
    AiModelNotFound,
    AiContextTooLarge,
    /// El tope diario o mensual de la persona.
    AiBudgetReached,
    AiNetwork,
    AiServer,
    AiInvalidResponse,
    AiPreviewRequired,
    /// La petición preparada ya no vale: hay que prepararla otra vez.
    AiStale,
    /// La clave o la pregunta no tienen una forma admisible.
    AiInvalid,
    NoteNotConfigured,
    NoteFolder,
    NoteUnsafe,
    NoteMarks,
    NoteIo,
    /// Sin *client ID*: no se ofrece.
    GithubAppNotConfigured,
    GithubAppRejected,
    GithubAppExpired,
    GithubAppDenied,
    GithubAppCancelled,
}

/// Un código común o uno propio; en TypeScript, la unión de las dos listas.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(untagged)]
#[ts(export, rename = "FeatureCode")]
pub enum FeatureCodeDto {
    Common(ErrorCodeDto),
    Own(FeatureErrorCodeDto),
}

impl From<ErrorCodeDto> for FeatureCodeDto {
    fn from(code: ErrorCodeDto) -> Self {
        Self::Common(code)
    }
}

impl From<FeatureErrorCodeDto> for FeatureCodeDto {
    fn from(code: FeatureErrorCodeDto) -> Self {
        Self::Own(code)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(export, rename = "FeatureError")]
pub struct FeatureErrorDto {
    pub code: FeatureCodeDto,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, rename = "AiProvider")]
pub enum AiProviderDto {
    #[serde(rename = "anthropic")]
    Anthropic,
    #[serde(rename = "openai")]
    OpenAiCompatible,
}

impl From<AiProviderKind> for AiProviderDto {
    fn from(kind: AiProviderKind) -> Self {
        match kind {
            AiProviderKind::Anthropic => Self::Anthropic,
            AiProviderKind::OpenAiCompatible => Self::OpenAiCompatible,
        }
    }
}

impl From<AiProviderDto> for AiProviderKind {
    fn from(dto: AiProviderDto) -> Self {
        match dto {
            AiProviderDto::Anthropic => Self::Anthropic,
            AiProviderDto::OpenAiCompatible => Self::OpenAiCompatible,
        }
    }
}

fn count(value: u64) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "Assistant")]
pub struct AssistantDto {
    pub enabled: bool,
    pub provider: AiProviderDto,
    pub base_url: String,
    pub model: String,
    /// A qué servidor se enviaría; `null` sin una dirección válida.
    pub host: Option<String>,
    /// El destino de la clave; se devuelve al guardarla.
    pub origin: Option<String>,
    /// En este equipo: la clave es opcional.
    pub local: bool,
    /// Hay una clave en el llavero para este destino. Apagado, no se mira.
    pub has_key: bool,
    pub max_output_tokens: u32,
    pub daily_token_limit: u32,
    pub monthly_token_limit: u32,
    /// Microdólares por millón de tokens, puestos por la persona.
    pub input_price: Option<u32>,
    pub output_price: Option<u32>,
    pub day_tokens: u32,
    pub month_tokens: u32,
}

impl From<AssistantStatus> for AssistantDto {
    fn from(status: AssistantStatus) -> Self {
        let settings = status.settings;
        Self {
            enabled: settings.enabled,
            provider: settings.provider.into(),
            base_url: settings.base_url,
            model: settings.model,
            local: status.endpoint.as_ref().is_some_and(|each| each.loopback),
            origin: status.endpoint.as_ref().map(|each| each.origin.clone()),
            host: status.endpoint.map(|endpoint| endpoint.host),
            has_key: status.has_key,
            max_output_tokens: settings.max_output_tokens,
            daily_token_limit: count(settings.daily_token_limit),
            monthly_token_limit: count(settings.monthly_token_limit),
            input_price: settings.input_price.map(count),
            output_price: settings.output_price.map(count),
            day_tokens: count(status.ledger.day_tokens),
            month_tokens: count(status.ledger.month_tokens),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "AiModel")]
pub struct AiModelDto {
    pub id: String,
    pub name: String,
    pub context_tokens: Option<u32>,
}

impl From<AiModel> for AiModelDto {
    fn from(model: AiModel) -> Self {
        Self {
            id: model.id,
            name: model.name,
            context_tokens: model.context_tokens.map(count),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "RepoSharing")]
pub struct RepoSharingDto {
    pub repo_id: String,
    pub owner: String,
    pub name: String,
    pub visibility: VisibilityDto,
    /// Privado o etiquetado: solo se comparte si se incluye.
    pub sensitive: bool,
    pub included: bool,
}

impl From<RepoSharing> for RepoSharingDto {
    fn from(sharing: RepoSharing) -> Self {
        Self {
            repo_id: sharing.repo.id.0.to_string(),
            owner: sharing.repo.owner,
            name: sharing.repo.name,
            visibility: sharing.repo.visibility.into(),
            sensitive: sharing.sensitive,
            included: sharing.included,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "AiLogStep")]
pub struct AiLogStepDto {
    pub job_id: String,
    pub step: u32,
}

/// Sobre qué se pregunta.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export, rename = "AiSubject")]
pub enum AiSubjectDto {
    /// Resumen y preguntas libres.
    Overview,
    DependencyAlert {
        repo_id: String,
        number: u32,
    },
    Secret {
        repo_id: String,
        number: u32,
    },
    PullRequest {
        repo_id: String,
        number: u32,
    },
    Ci {
        repo_id: String,
        run_id: String,
        /// El registro solo se incluye si la persona elige un paso.
        log: Option<AiLogStepDto>,
    },
}

impl AiSubjectDto {
    /// `None` si algún identificador no es un número.
    #[must_use]
    pub fn subject(&self) -> Option<Subject> {
        let id = |text: &str| text.parse::<u64>().ok();
        let repo = |text: &str| id(text).map(RepoId);
        Some(match self {
            Self::Overview => Subject::Overview,
            Self::DependencyAlert { repo_id, number } => Subject::DependencyAlert {
                repo: repo(repo_id)?,
                number: *number,
            },
            Self::Secret { repo_id, number } => Subject::Secret {
                repo: repo(repo_id)?,
                number: *number,
            },
            Self::PullRequest { repo_id, number } => Subject::PullRequest {
                repo: repo(repo_id)?,
                number: *number,
            },
            Self::Ci {
                repo_id,
                run_id,
                log,
            } => Subject::Ci {
                repo: repo(repo_id)?,
                run: RunId(id(run_id)?),
                log: match log {
                    Some(step) => Some((JobId(id(&step.job_id)?), step.step)),
                    None => None,
                },
            },
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "AiMessage")]
pub struct AiMessageDto {
    /// Del asistente; si no, de la persona (con los datos).
    pub assistant: bool,
    pub text: String,
}

/// Exactamente lo que se enviará.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "AiPreview")]
pub struct AiPreviewDto {
    /// Lo que hay que pasar para enviarlo.
    pub id: u32,
    pub provider: AiProviderDto,
    pub host: String,
    pub url: String,
    pub model: String,
    pub system: String,
    pub messages: Vec<AiMessageDto>,
    /// El cuerpo de la petición, byte a byte.
    pub body: String,
    pub estimated_input_tokens: u32,
    pub max_output_tokens: u32,
    /// Microdólares como mucho; solo con los precios de la persona.
    pub estimated_cost: Option<u32>,
    /// Todavía no se ha enviado nada a este destino: hay que enseñar esto antes.
    pub first_time: bool,
    /// Repositorios (`propietario/repo`) que entran en la petición, contando los de la conversación reenviada.
    pub included: Vec<String>,
    /// Repositorios que se quedan fuera; no se envían.
    pub omitted: Vec<String>,
}

impl AiPreviewDto {
    #[must_use]
    pub fn new(id: u32, prepared: &PreparedRequest) -> Self {
        let path = match prepared.endpoint.provider {
            AiProviderKind::Anthropic => "/v1/messages",
            AiProviderKind::OpenAiCompatible => "/chat/completions",
        };
        Self {
            id,
            provider: prepared.endpoint.provider.into(),
            host: prepared.endpoint.host.clone(),
            url: format!("{}{path}", prepared.endpoint.base),
            model: prepared.prompt.model.clone(),
            system: prepared.prompt.system.clone(),
            messages: prepared
                .prompt
                .messages
                .iter()
                .map(|message| AiMessageDto {
                    assistant: message.role == AiRole::Assistant,
                    text: message.text.clone(),
                })
                .collect(),
            body: prepared.body.clone(),
            estimated_input_tokens: count(prepared.estimated_input_tokens),
            max_output_tokens: prepared.prompt.max_output_tokens,
            estimated_cost: prepared.estimated_cost.map(count),
            first_time: prepared.first_time,
            included: prepared.included.clone(),
            omitted: prepared.omitted.clone(),
        }
    }
}

mirror_enum!(AiStopDto as "AiStop" from AiStop { Complete, Truncated, Refused, Stopped });

/// Lo que llega por el canal mientras se contesta. El texto es texto plano.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export, rename = "AiUpdate")]
pub enum AiUpdateDto {
    Delta {
        text: String,
    },
    Done {
        stop: AiStopDto,
        input_tokens: Option<u32>,
        output_tokens: Option<u32>,
    },
}

impl From<AiAnswer> for AiUpdateDto {
    fn from(answer: AiAnswer) -> Self {
        Self::Done {
            stop: answer.stop.into(),
            input_tokens: answer.usage.input.map(count),
            output_tokens: answer.usage.output.map(count),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "NoteSettings")]
pub struct NoteSettingsDto {
    pub automatic: bool,
    /// Vacía: sin elegir.
    pub folder: String,
    pub hide_private_names: bool,
}

impl From<NoteSettings> for NoteSettingsDto {
    fn from(settings: NoteSettings) -> Self {
        Self {
            automatic: settings.automatic,
            folder: settings.folder,
            hide_private_names: settings.hide_private_names,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export, rename = "WrittenNote")]
pub struct WrittenNoteDto {
    pub path: String,
    /// `AAAA-Www`.
    pub week: String,
}

impl From<WrittenNote> for WrittenNoteDto {
    fn from(written: WrittenNote) -> Self {
        Self {
            path: written.path,
            week: written.week.to_string(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "GitHubInstallation")]
pub struct GitHubInstallationDto {
    pub owner: String,
    pub owner_type: OwnerTypeDto,
    pub all_repositories: bool,
    pub suspended: bool,
    /// Nombres de los repositorios que abre, sin los excluidos.
    pub repos: Vec<String>,
}

impl From<InstallationAccess> for GitHubInstallationDto {
    fn from(access: InstallationAccess) -> Self {
        Self {
            owner: access.installation.owner,
            owner_type: access.installation.owner_type.into(),
            all_repositories: access.installation.all_repositories,
            suspended: access.installation.suspended,
            repos: access.repos,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "GitHubSession")]
pub enum GitHubSessionDto {
    None,
    Active,
    /// Hay que volver a entrar.
    Expired,
}

impl From<SessionState> for GitHubSessionDto {
    fn from(state: SessionState) -> Self {
        match state {
            SessionState::None => Self::None,
            SessionState::Active => Self::Active,
            SessionState::Expired => Self::Expired,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "GitHubApp")]
pub struct GitHubAppDto {
    /// Hay *client ID*; sin él la opción no se ofrece.
    pub configured: bool,
    pub session: GitHubSessionDto,
    /// Para instalar la aplicación en otro propietario; `null` sin su nombre.
    pub install_url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "DeviceCode")]
pub struct DeviceCodeDto {
    /// Lo que la persona escribe en GitHub.
    pub user_code: String,
    pub verification_uri: String,
    /// Segundos.
    pub expires_in: u32,
}

impl From<&DeviceCode> for DeviceCodeDto {
    fn from(code: &DeviceCode) -> Self {
        Self {
            user_code: code.user_code.clone(),
            verification_uri: code.verification_uri.as_str().to_owned(),
            expires_in: count(code.expires_in.as_secs()),
        }
    }
}
