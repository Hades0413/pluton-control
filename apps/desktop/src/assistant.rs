//! El asistente y la nota semanal sobre el núcleo abierto. La conversación y la petición preparada viven aquí, en
//! memoria: la interfaz solo recibe lo que se enseña y no puede inventar lo que se envía.

use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use pluton_adapters::{AiHttp, LocalNoteFiles, LocalState};
use pluton_application::ports::{ConfigRepository, NoteFileError, ProviderError};
use pluton_application::{
    AppError, Assistant, AssistantError, Context, Conversation, NoteError, PreparedRequest,
    SecretString, WeeklyNote,
};
use pluton_contract::{
    AiModelDto, AiPreviewDto, AiSubjectDto, AiUpdateDto, AssistantDto, ErrorCodeDto,
    FeatureCodeDto, FeatureErrorCodeDto, NoteSettingsDto, RepoSharingDto, WrittenNoteDto,
};
use pluton_domain::id::RepoId;
use secrecy::ExposeSecret;
use tokio::sync::Notify;

use crate::backend::{Core, Ports, code};

pub type AiFuture<'a, T> = Pin<Box<dyn Future<Output = Result<T, FeatureCodeDto>> + Send + 'a>>;
/// Falso cuando ya nadie escucha.
pub type Updates = Box<dyn Fn(AiUpdateDto) -> bool + Send + Sync>;

#[derive(Default)]
struct ChatState {
    last: u32,
    /// Cambia al empezar de cero: lo que venga de antes ya no entra.
    generation: u64,
    prepared: Option<(u32, PreparedRequest)>,
    conversation: Conversation,
    stop: Option<Arc<Notify>>,
}

/// Lo que se recuerda de la conversación, solo mientras la aplicación está abierta.
#[derive(Default)]
pub struct Chat(Mutex<ChatState>);

impl ChatState {
    /// Conversación nueva: se detiene lo que se estuviera contestando.
    fn restart(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        if let Some(stop) = self.stop.take() {
            stop.notify_one();
        }
        self.prepared = None;
        self.conversation = Conversation::default();
    }
}

impl Chat {
    fn state(&self) -> MutexGuard<'_, ChatState> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

pub trait AssistantBackend {
    fn assistant(&self) -> AiFuture<'_, AssistantDto>;
    fn set_ai_key(&self, key: SecretString, origin: String) -> AiFuture<'_, ()>;
    fn delete_ai_key(&self) -> AiFuture<'_, ()>;
    fn ai_models(&self) -> AiFuture<'_, Vec<AiModelDto>>;
    fn ai_sharing(&self) -> AiFuture<'_, Vec<RepoSharingDto>>;
    fn set_ai_included(&self, repo: RepoId, included: bool) -> AiFuture<'_, ()>;
    fn prepare_ai(
        &self,
        subject: AiSubjectDto,
        question: Option<String>,
        follow_up: bool,
    ) -> AiFuture<'_, AiPreviewDto>;
    fn send_ai(&self, id: u32, accepted: bool, updates: Updates) -> AiFuture<'_, ()>;
    fn stop_ai(&self);
    fn reset_ai(&self);
    fn note_settings(&self) -> AiFuture<'_, NoteSettingsDto>;
    fn write_note(&self) -> AiFuture<'_, WrittenNoteDto>;
    /// La escritura sola de cada semana; no hace nada si no está activada.
    fn write_note_if_due(&self) -> AiFuture<'_, ()>;
}

/// El código estable de cada fallo del asistente.
pub fn assistant_code(error: AssistantError) -> FeatureCodeDto {
    use FeatureErrorCodeDto as Own;
    match error {
        AssistantError::App(error) => code(error).into(),
        AssistantError::Provider(error) => match error {
            ProviderError::KeyRejected => Own::AiKeyRejected,
            ProviderError::Forbidden => Own::AiForbidden,
            ProviderError::Rejected => Own::AiRejected,
            ProviderError::Quota => Own::AiQuota,
            ProviderError::ModelNotFound => Own::AiModelNotFound,
            ProviderError::ContextTooLarge => Own::AiContextTooLarge,
            ProviderError::Unreachable | ProviderError::Network => Own::AiNetwork,
            ProviderError::Server => Own::AiServer,
            ProviderError::InvalidResponse => Own::AiInvalidResponse,
        }
        .into(),
        AssistantError::Disabled => Own::AiDisabled.into(),
        AssistantError::NotConfigured => Own::AiNotConfigured.into(),
        AssistantError::NoKey => Own::AiNoKey.into(),
        AssistantError::BudgetReached => Own::AiBudgetReached.into(),
        AssistantError::PreviewRequired => Own::AiPreviewRequired.into(),
        AssistantError::Stale => Own::AiStale.into(),
        AssistantError::Invalid => Own::AiInvalid.into(),
    }
}

pub fn note_code(error: NoteError) -> FeatureCodeDto {
    use FeatureErrorCodeDto as Own;
    match error {
        NoteError::App(error) => code(error).into(),
        NoteError::File(NoteFileError::Folder) => Own::NoteFolder.into(),
        NoteError::File(NoteFileError::Unsafe) => Own::NoteUnsafe.into(),
        NoteError::File(NoteFileError::Marks) => Own::NoteMarks.into(),
        NoteError::File(NoteFileError::Io) => Own::NoteIo.into(),
        NoteError::NotConfigured => Own::NoteNotConfigured.into(),
    }
}

type UseCase<'a, P> = Assistant<
    'a,
    <P as Ports>::GitHub,
    <P as Ports>::Secrets,
    <P as Ports>::Data,
    <P as Ports>::Config,
    <P as Ports>::Clock,
    LocalState,
    AiHttp,
    LocalState,
>;

impl<P: Ports> Core<P> {
    fn use_case(&self) -> UseCase<'_, P> {
        Assistant {
            github: &self.github,
            secrets: &self.secrets,
            data: &self.data,
            config: &self.config,
            clock: &self.clock,
            triage: &self.state,
            provider: &self.ai,
            store: &self.state,
        }
    }

    fn note(
        &self,
    ) -> WeeklyNote<'_, P::Data, P::Config, P::Clock, LocalState, LocalState, LocalNoteFiles> {
        WeeklyNote {
            data: &self.data,
            config: &self.config,
            clock: &self.clock,
            triage: &self.state,
            store: &self.state,
            files: &self.note_files,
        }
    }
}

impl<P: Ports> AssistantBackend for Core<P> {
    fn assistant(&self) -> AiFuture<'_, AssistantDto> {
        Box::pin(async move {
            let status = self.use_case().status(&Context::local()).await;
            Ok(status.map_err(assistant_code)?.into())
        })
    }

    fn set_ai_key(&self, key: SecretString, origin: String) -> AiFuture<'_, ()> {
        Box::pin(async move {
            // Al pegar suelen colarse espacios o un salto de línea.
            let key = SecretString::from(key.expose_secret().trim());
            let ctx = Context::local();
            let done = self.use_case().set_key(&ctx, &key, &origin).await;
            done.map_err(assistant_code)
        })
    }

    fn delete_ai_key(&self) -> AiFuture<'_, ()> {
        Box::pin(async move {
            let done = self.use_case().delete_key(&Context::local()).await;
            done.map_err(assistant_code)
        })
    }

    fn ai_models(&self) -> AiFuture<'_, Vec<AiModelDto>> {
        Box::pin(async move {
            let models = self.use_case().models(&Context::local()).await;
            Ok(models
                .map_err(assistant_code)?
                .into_iter()
                .map(Into::into)
                .collect())
        })
    }

    fn ai_sharing(&self) -> AiFuture<'_, Vec<RepoSharingDto>> {
        Box::pin(async move {
            let repos = self.use_case().sharing(&Context::local()).await;
            Ok(repos
                .map_err(assistant_code)?
                .into_iter()
                .map(Into::into)
                .collect())
        })
    }

    fn set_ai_included(&self, repo: RepoId, included: bool) -> AiFuture<'_, ()> {
        Box::pin(async move {
            let ctx = Context::local();
            let done = self.use_case().set_included(&ctx, repo, included).await;
            done.map_err(assistant_code)
        })
    }

    fn prepare_ai(
        &self,
        subject: AiSubjectDto,
        question: Option<String>,
        follow_up: bool,
    ) -> AiFuture<'_, AiPreviewDto> {
        Box::pin(async move {
            let subject = subject
                .subject()
                .ok_or(FeatureCodeDto::from(ErrorCodeDto::InvalidId))?;
            let (conversation, generation) = {
                let mut chat = self.chat.state();
                chat.prepared = None;
                if !follow_up {
                    chat.restart();
                }
                (chat.conversation.clone(), chat.generation)
            };
            let prepared = self
                .use_case()
                .prepare(
                    &Context::local(),
                    subject,
                    question.as_deref(),
                    &conversation,
                )
                .await
                .map_err(assistant_code)?;
            let mut chat = self.chat.state();
            // Se ha empezado de cero mientras se preparaba.
            if chat.generation != generation {
                return Err(FeatureErrorCodeDto::AiStale.into());
            }
            chat.last = chat.last.wrapping_add(1);
            let preview = AiPreviewDto::new(chat.last, &prepared);
            chat.prepared = Some((chat.last, prepared));
            drop(chat);
            Ok(preview)
        })
    }

    fn send_ai(&self, id: u32, accepted: bool, updates: Updates) -> AiFuture<'_, ()> {
        Box::pin(async move {
            let stop = Arc::new(Notify::new());
            let (prepared, generation) = {
                let mut chat = self.chat.state();
                let prepared = chat
                    .prepared
                    .as_ref()
                    .filter(|(ready, _)| *ready == id)
                    .map(|(_, prepared)| prepared.clone())
                    .ok_or(FeatureCodeDto::from(FeatureErrorCodeDto::AiStale))?;
                // Cada petición preparada se envía una vez; una respuesta a la vez.
                chat.prepared = None;
                if let Some(previous) = chat.stop.replace(Arc::clone(&stop)) {
                    previous.notify_one();
                }
                let generation = chat.generation;
                drop(chat);
                (prepared, generation)
            };
            let mut shown = String::new();
            let mut sink = |delta: &str| {
                shown.push_str(delta);
                let update = AiUpdateDto::Delta {
                    text: delta.to_owned(),
                };
                // Sin nadie escuchando no se sigue gastando.
                if !updates(update) {
                    stop.notify_one();
                }
            };
            let answer = self
                .use_case()
                .send(
                    &Context::local(),
                    &prepared,
                    accepted,
                    &mut sink,
                    stop.notified(),
                )
                .await;
            match answer {
                Ok(answer) => {
                    let mut chat = self.chat.state();
                    if chat.generation == generation {
                        chat.conversation.record(&prepared, &answer.text);
                    }
                    drop(chat);
                    updates(answer.into());
                    Ok(())
                }
                Err(error) => {
                    // Si no llegó a salir, se puede aceptar la vista previa y volver a intentar.
                    if error == AssistantError::PreviewRequired {
                        let mut chat = self.chat.state();
                        if chat.generation == generation {
                            chat.prepared = Some((id, prepared));
                        }
                    }
                    Err(assistant_code(error))
                }
            }
        })
    }

    fn stop_ai(&self) {
        if let Some(stop) = &self.chat.state().stop {
            stop.notify_one();
        }
    }

    fn reset_ai(&self) {
        self.chat.state().restart();
    }

    fn note_settings(&self) -> AiFuture<'_, NoteSettingsDto> {
        Box::pin(async move {
            let preferences = self.config.preferences(&Context::local()).await;
            let preferences = preferences.map_err(|error| code(AppError::from(error)))?;
            Ok(preferences.note.into())
        })
    }

    fn write_note(&self) -> AiFuture<'_, WrittenNoteDto> {
        Box::pin(async move {
            let written = self.note().write(&Context::local()).await;
            Ok(written.map_err(note_code)?.into())
        })
    }

    fn write_note_if_due(&self) -> AiFuture<'_, ()> {
        Box::pin(async move {
            if let Err(error) = self.note().write_if_due(&Context::local()).await {
                tracing::warn!(%error, "the weekly note could not be written");
            }
            Ok(())
        })
    }
}
