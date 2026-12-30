//! `pluton ai …` y `pluton note`.

use std::future::Future;

use pluton_adapters::{AiHttp, DeviceFlow, LocalNoteFiles, LocalState};
use pluton_application::ports::{
    AlertSource, CiSource, Clock, ConfigRepository, DataRepository, DeploymentSource, DetailSource,
    IdentityProvider, InstallationSource, NoteFileError, ProviderError, PullRequestSource,
    RepoSource, SecretStore,
};
use pluton_application::{
    Assistant, AssistantError, Context, Conversation, NoteError, PreparedRequest, Subject,
    WeeklyNote,
};
use pluton_contract::{AiModelDto, AiPreviewDto, AiUpdateDto, WrittenNoteDto};
use pluton_domain::ai::AiStop;
use tokio::runtime::Runtime;
use tokio::sync::mpsc;

use crate::args::{AccountCommand, AiCommand, Cli, Command};
use crate::commands::{App, Streams, refresh, unless_interrupted};
use crate::input::{Input, InputError};
use crate::text::clean;
use crate::{exit, github_app};

/// Lo que solo hace falta para estas órdenes.
pub struct Extra<'a> {
    pub ai: &'a AiHttp,
    pub files: &'a LocalNoteFiles,
    pub device: &'a DeviceFlow,
}

fn explain(error: AssistantError) -> Option<(&'static str, u8)> {
    Some(match error {
        AssistantError::App(_) => return None,
        AssistantError::Disabled => (
            "El asistente está apagado: pon assistant = true en config.toml.",
            exit::FAILURE,
        ),
        AssistantError::NotConfigured => (
            "Falta configurar el asistente en config.toml: ai_provider, ai_base_url (si es «openai») y ai_model \
             (lista: pluton ai models).",
            exit::FAILURE,
        ),
        AssistantError::NoKey => ("No hay clave para ese destino: pluton ai key", exit::ACCESS),
        AssistantError::BudgetReached => (
            "Se superaría el tope de tokens del día o del mes (ai_daily_tokens, ai_monthly_tokens).",
            exit::FAILURE,
        ),
        AssistantError::PreviewRequired => (
            "Es la primera vez que se envía a ese destino: revisa la vista previa y repite con --yes.",
            exit::USAGE,
        ),
        AssistantError::Stale => (
            "La configuración ha cambiado mientras tanto: repite la orden.",
            exit::FAILURE,
        ),
        AssistantError::Invalid => ("La clave o la pregunta no son válidas.", exit::USAGE),
        AssistantError::Provider(error) => match error {
            ProviderError::KeyRejected => ("El proveedor rechaza la clave.", exit::ACCESS),
            ProviderError::Forbidden => (
                "El proveedor no permite esta petición con tu cuenta o desde tu región.",
                exit::ACCESS,
            ),
            ProviderError::Rejected => (
                "El proveedor rechaza la petición: puede ser demasiado larga, un parámetro que no admite o un límite \
                 de gasto.",
                exit::FAILURE,
            ),
            ProviderError::Quota => (
                "Sin saldo o limitado por el proveedor: revisa tu cuenta o espera.",
                exit::FAILURE,
            ),
            ProviderError::ModelNotFound => (
                "El modelo no existe o tu clave no lo tiene: pluton ai models",
                exit::FAILURE,
            ),
            ProviderError::ContextTooLarge => {
                ("Es demasiado para enviarlo de una vez.", exit::FAILURE)
            }
            ProviderError::Unreachable | ProviderError::Network => (
                "No se pudo hablar con el proveedor: revisa la red y la dirección.",
                exit::FAILURE,
            ),
            ProviderError::Server => ("El proveedor respondió con un error.", exit::FAILURE),
            ProviderError::InvalidResponse => (
                "Respuesta inesperada del proveedor: revisa la dirección y el modelo.",
                exit::FAILURE,
            ),
        },
    })
}

fn failed(streams: &mut Streams<'_>, error: AssistantError) -> u8 {
    match (error, explain(error)) {
        (_, Some((message, code))) => {
            streams.note(message);
            code
        }
        (AssistantError::App(error), None) => streams.fail(error),
        (_, None) => exit::FAILURE,
    }
}

fn note_failed(streams: &mut Streams<'_>, error: NoteError) -> u8 {
    let message = match error {
        NoteError::App(error) => return streams.fail(error),
        NoteError::NotConfigured => {
            "Elige la carpeta de la nota: note_folder = \"/ruta/completa\" en config.toml."
        }
        NoteError::File(NoteFileError::Folder) => "La carpeta de la nota no existe.",
        NoteError::File(NoteFileError::Unsafe) => {
            "La nota de esta semana es un enlace, no es texto o es demasiado grande: no se toca."
        }
        NoteError::File(NoteFileError::Marks) => {
            "La nota de esta semana no tiene sus dos marcas de Plutón Control: no se toca. Renómbrala o restáuralas."
        }
        NoteError::File(NoteFileError::Io) => "No se pudo escribir la nota.",
    };
    streams.note(message);
    exit::FAILURE
}

fn preview_text(prepared: &PreparedRequest) -> String {
    let preview = AiPreviewDto::new(0, prepared);
    let cost = preview.estimated_cost.map_or_else(String::new, |micro| {
        format!(
            ", como mucho {}.{:04} USD con tus precios",
            micro / 1_000_000,
            micro % 1_000_000 / 100
        )
    });
    let omitted = if preview.omitted.is_empty() {
        String::new()
    } else {
        format!(
            "No se incluyen (privacidad): {}\n",
            clean(&preview.omitted.join(", "))
        )
    };
    // El cuerpo es JSON de una línea: los controles ya van escapados.
    format!(
        "Se enviará a {} ({}), modelo {}.\nUnos {} tokens de entrada y hasta {} de salida{cost}.\n{omitted}\
         Cuerpo exacto:\n{}\n",
        preview.host,
        preview.url,
        preview.model,
        preview.estimated_input_tokens,
        preview.max_output_tokens,
        preview.body
    )
}

type UseCase<'a, G, S, D, C, K> = Assistant<'a, G, S, D, C, K, LocalState, AiHttp, LocalState>;

/// Ejecuta `ai`, `note` y lo de «Conectar con GitHub».
pub fn run_extra<G, S, D, C, K, F>(
    app: &App<'_, G, S, D, C, K>,
    extra: &Extra<'_>,
    cli: &Cli,
    runtime: &Runtime,
    input: &mut dyn Input,
    streams: &mut Streams<'_>,
    interrupt: impl FnOnce() -> F,
) -> u8
where
    G: IdentityProvider
        + RepoSource
        + AlertSource
        + PullRequestSource
        + CiSource
        + DeploymentSource
        + DetailSource
        + InstallationSource,
    S: SecretStore,
    D: DataRepository,
    C: ConfigRepository,
    K: Clock,
    F: Future<Output = ()> + Send,
{
    let ctx = Context::local();
    let assistant = Assistant {
        github: app.github,
        secrets: app.secrets,
        data: app.data,
        config: app.config,
        clock: app.clock,
        triage: app.state,
        provider: extra.ai,
        store: app.state,
    };
    match &cli.command {
        Some(Command::Note) => note(app, extra, cli, runtime, streams, interrupt),
        Some(Command::Account(AccountCommand::Github { sign_out })) => {
            github_app::login(app, extra, cli, *sign_out, runtime, streams, interrupt)
        }
        Some(Command::Account(AccountCommand::Add { owner, .. })) => {
            github_app::add(app, extra, cli, owner, runtime, streams)
        }
        Some(Command::Ai(AiCommand::Key { delete })) => {
            key(&assistant, *delete, runtime, input, streams)
        }
        Some(Command::Ai(AiCommand::Models | AiCommand::Ask { preview: false, .. }))
            if cli.offline =>
        {
            streams
                .note("Eso necesita red: quita --offline (con «ask --preview» no se envía nada).");
            exit::USAGE
        }
        Some(Command::Ai(AiCommand::Models)) => match runtime.block_on(assistant.models(&ctx)) {
            Ok(models) => {
                let models: Vec<AiModelDto> = models.into_iter().map(Into::into).collect();
                streams.report(cli.json, &models, |models| model_lines(models), exit::OK)
            }
            Err(error) => failed(streams, error),
        },
        Some(Command::Ai(AiCommand::Ask {
            question,
            preview,
            yes,
        })) => {
            let prepared = runtime.block_on(assistant.prepare(
                &ctx,
                Subject::Overview,
                question.as_deref(),
                &Conversation::default(),
            ));
            let prepared = match prepared {
                Ok(prepared) => prepared,
                Err(error) => return failed(streams, error),
            };
            if *preview {
                if let Err(error) = runtime.block_on(assistant.previewed(&ctx, &prepared)) {
                    return failed(streams, error);
                }
                return streams.report(
                    cli.json,
                    &AiPreviewDto::new(0, &prepared),
                    |_| preview_text(&prepared),
                    exit::OK,
                );
            }
            let mut accepted = *yes;
            if prepared.first_time {
                // La primera vez con un destino hay que haber visto qué se envía: `--yes` solo no basta.
                let seen = match runtime.block_on(assistant.previewed(&ctx, &prepared)) {
                    Ok(seen) => seen,
                    Err(error) => return failed(streams, error),
                };
                if !(*yes && seen) {
                    streams.note(&preview_text(&prepared));
                    if *yes || !input.is_terminal() {
                        streams.note(
                            "No se ha enviado nada. Revisa esta vista previa y repite la orden con --yes.",
                        );
                        return exit::USAGE;
                    }
                    streams.note("¿Enviar? [s/N]");
                    if !input.confirm() {
                        streams.note("No se ha enviado nada.");
                        return exit::OK;
                    }
                    accepted = true;
                }
            }
            let request = (prepared, accepted, cli.json);
            answer(&assistant, &request, runtime, streams, interrupt())
        }
        _ => exit::USAGE,
    }
}

fn model_lines(models: &[AiModelDto]) -> String {
    let mut out = String::new();
    for model in models {
        out.push_str(&clean(&model.id));
        out.push('\n');
    }
    out
}

fn note<G, S, D, C, K, F>(
    app: &App<'_, G, S, D, C, K>,
    extra: &Extra<'_>,
    cli: &Cli,
    runtime: &Runtime,
    streams: &mut Streams<'_>,
    interrupt: impl FnOnce() -> F,
) -> u8
where
    G: IdentityProvider
        + RepoSource
        + AlertSource
        + PullRequestSource
        + CiSource
        + DeploymentSource,
    S: SecretStore,
    D: DataRepository,
    C: ConfigRepository,
    K: Clock,
    F: Future<Output = ()>,
{
    let ctx = Context::local();
    if !cli.offline {
        let refreshed = runtime
            .block_on(async { unless_interrupted(refresh(app, &ctx, streams), interrupt()).await });
        match refreshed {
            None => return exit::INTERRUPTED,
            Some(Err(error)) => return streams.fail(error),
            Some(Ok(_)) => {}
        }
    }
    let note = WeeklyNote {
        data: app.data,
        config: app.config,
        clock: app.clock,
        triage: app.state,
        store: app.state,
        files: extra.files,
    };
    match runtime.block_on(note.write(&ctx)) {
        Ok(written) => streams.report(
            cli.json,
            &WrittenNoteDto::from(written),
            |note| {
                format!(
                    "Nota de la semana {} escrita en {}\n",
                    note.week,
                    clean(&note.path)
                )
            },
            exit::OK,
        ),
        Err(error) => note_failed(streams, error),
    }
}

fn key<G, S, D, C, K>(
    assistant: &UseCase<'_, G, S, D, C, K>,
    delete: bool,
    runtime: &Runtime,
    input: &mut dyn Input,
    streams: &mut Streams<'_>,
) -> u8
where
    G: DetailSource + CiSource,
    S: SecretStore,
    D: DataRepository,
    C: ConfigRepository,
    K: Clock,
{
    let ctx = Context::local();
    let (done, message) = if delete {
        (
            runtime.block_on(assistant.delete_key(&ctx)),
            "Clave borrada.",
        )
    } else {
        // Se enseña a dónde va antes de pedirla, y solo se guarda para ese destino.
        let status = match runtime.block_on(assistant.status(&ctx)) {
            Ok(status) => status,
            Err(error) => return failed(streams, error),
        };
        let Some(origin) = status.endpoint.map(|endpoint| endpoint.origin) else {
            return failed(streams, AssistantError::NotConfigured);
        };
        streams.note(&format!("Clave para {origin}"));
        let secret = match input.api_key(streams.err) {
            Ok(secret) => secret,
            Err(InputError::Cancelled) => return exit::INTERRUPTED,
            Err(_) => {
                streams.note("Lo recibido no puede ser una clave.");
                return exit::USAGE;
            }
        };
        (
            runtime.block_on(assistant.set_key(&ctx, &secret, &origin)),
            "Clave guardada en el llavero para el destino configurado.",
        )
    };
    match done {
        Ok(()) => {
            streams.note(message);
            exit::OK
        }
        Err(error) => failed(streams, error),
    }
}

/// Envía y escribe la respuesta según llega. `request` es la petición, si se ha aceptado y si la salida es JSON.
fn answer<G, S, D, C, K>(
    assistant: &UseCase<'_, G, S, D, C, K>,
    request: &(PreparedRequest, bool, bool),
    runtime: &Runtime,
    streams: &mut Streams<'_>,
    interrupt: impl Future<Output = ()> + Send,
) -> u8
where
    G: DetailSource + CiSource,
    S: SecretStore,
    D: DataRepository,
    C: ConfigRepository,
    K: Clock,
{
    let (prepared, accepted, json) = request;
    let ctx = Context::local();
    let out = &mut *streams.out;
    // La salida no puede cruzar hilos: el texto llega por un canal, acotado por el tamaño máximo de la respuesta, y se
    // escribe aquí según llega.
    let (sender, mut receiver) = mpsc::unbounded_channel::<String>();
    let (answer, ()) = runtime.block_on(async {
        tokio::join!(
            async {
                let mut sink = move |delta: &str| {
                    sender.send(delta.to_owned()).ok();
                };
                let answer = assistant
                    .send(&ctx, prepared, *accepted, &mut sink, interrupt)
                    .await;
                drop(sink);
                answer
            },
            async {
                while let Some(delta) = receiver.recv().await {
                    if !json {
                        // Una tubería cerrada se nota al final.
                        out.write_all(delta.as_bytes())
                            .and_then(|()| out.flush())
                            .ok();
                    }
                }
            }
        )
    });
    let answer = match answer {
        Ok(answer) => answer,
        Err(error) => return failed(streams, error),
    };
    let (code, warning) = match answer.stop {
        AiStop::Complete => (exit::OK, None),
        AiStop::Truncated => (
            exit::INCOMPLETE,
            Some("\nLa respuesta llegó al máximo de salida."),
        ),
        AiStop::Refused => (
            exit::INCOMPLETE,
            Some("\nEl modelo se ha negado a contestar."),
        ),
        AiStop::Stopped => (exit::INTERRUPTED, None),
    };
    if let Some(warning) = warning {
        streams.note(warning);
    }
    if !json {
        return streams.data("\n", code);
    }
    let text = answer.text.clone();
    let result = AiUpdateDto::from(answer);
    streams.report(
        true,
        &serde_json::json!({ "answer": text, "result": result }),
        |_| String::new(),
        code,
    )
}
