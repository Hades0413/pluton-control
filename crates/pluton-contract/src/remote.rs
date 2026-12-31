//! Actuar en GitHub. La ventana elige de una lista cerrada: aquí no caben rutas, verbos ni cuerpos libres.

use pluton_domain::id::RunId;
use pluton_domain::remote::{
    ActionEntry, ActionKind, ActionOutcome, MergeMethod, RemoteAction, RemotePowers, TokenWrites,
    Verdict,
};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "MergeMethod")]
pub enum MergeMethodDto {
    Merge,
    Squash,
    Rebase,
}

impl From<MergeMethod> for MergeMethodDto {
    fn from(method: MergeMethod) -> Self {
        match method {
            MergeMethod::Merge => Self::Merge,
            MergeMethod::Squash => Self::Squash,
            MergeMethod::Rebase => Self::Rebase,
        }
    }
}

impl From<MergeMethodDto> for MergeMethod {
    fn from(method: MergeMethodDto) -> Self {
        match method {
            MergeMethodDto::Merge => Self::Merge,
            MergeMethodDto::Squash => Self::Squash,
            MergeMethodDto::Rebase => Self::Rebase,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
#[ts(export, rename = "RemoteAction")]
pub enum RemoteActionDto {
    /// `head` es el commit que se ha visto: si la rama ha cambiado, no se fusiona.
    Merge {
        number: u32,
        method: MergeMethodDto,
        head: String,
        /// La rama en la que se ha dicho que entra: si ha cambiado, tampoco.
        base: String,
    },
    Approve {
        number: u32,
        body: String,
        head: String,
    },
    RequestChanges {
        number: u32,
        body: String,
        head: String,
    },
    Comment {
        number: u32,
        body: String,
    },
    Close {
        number: u32,
    },
    Reopen {
        number: u32,
    },
    Create {
        title: String,
        body: String,
        head: String,
        base: String,
        /// El último commit de lo que se ha enseñado: si en GitHub hay otro, no se crea.
        commit: String,
        draft: bool,
    },
    Rerun {
        run_id: String,
        only_failed: bool,
    },
    Cancel {
        run_id: String,
    },
}

impl RemoteActionDto {
    /// `None` si el identificador de la ejecución no es un número.
    #[must_use]
    pub fn into_action(self) -> Option<RemoteAction> {
        let run = |id: String| {
            // `parse` admite un «+» delante.
            let digits = id.bytes().all(|byte| byte.is_ascii_digit());
            digits.then(|| id.parse().ok().map(RunId)).flatten()
        };
        let review = |number, verdict, body, head| RemoteAction::Review {
            number,
            verdict,
            body,
            head,
        };
        Some(match self {
            Self::Merge {
                number,
                method,
                head,
                base,
            } => RemoteAction::Merge {
                number,
                method: method.into(),
                head,
                base,
            },
            Self::Approve { number, body, head } => review(number, Verdict::Approve, body, head),
            Self::RequestChanges { number, body, head } => {
                review(number, Verdict::RequestChanges, body, head)
            }
            Self::Comment { number, body } => RemoteAction::Comment { number, body },
            Self::Close { number } => RemoteAction::Close { number },
            Self::Reopen { number } => RemoteAction::Reopen { number },
            Self::Create {
                title,
                body,
                head,
                base,
                commit,
                draft,
            } => RemoteAction::Create {
                title,
                body,
                head,
                base,
                commit,
                draft,
            },
            Self::Rerun {
                run_id,
                only_failed,
            } => RemoteAction::Rerun {
                run: run(run_id)?,
                only_failed,
            },
            Self::Cancel { run_id } => RemoteAction::Cancel { run: run(run_id)? },
        })
    }
}

mirror_enum! {
    /// Si el token deja escribir; `unknown` se sabe al intentarlo.
    TokenWritesDto as "TokenWrites" from TokenWrites { Yes, No, Unknown }
}

mirror_enum! {
    RemoteActionKindDto as "RemoteActionKind" from ActionKind {
        Merge, Approve, RequestChanges, Comment, Close, Reopen, Create, Rerun, Cancel,
    }
}

mirror_enum! {
    RemoteOutcomeDto as "RemoteOutcome" from ActionOutcome { Uncertain, Done, Refused, NotSent }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "RemotePowers")]
pub struct RemotePowersDto {
    pub token: TokenWritesDto,
    /// La persona puede escribir en el repositorio.
    pub push: bool,
    pub methods: Vec<MergeMethodDto>,
    /// Es de trabajo o de cliente y no se ha activado actuar en ellos.
    pub label_locked: bool,
}

impl From<RemotePowers> for RemotePowersDto {
    fn from(powers: RemotePowers) -> Self {
        Self {
            token: powers.token.into(),
            push: powers.push,
            methods: powers.methods.into_iter().map(Into::into).collect(),
            label_locked: powers.label_locked,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(export, rename = "RemoteDone")]
pub struct RemoteDoneDto {
    /// El número del PR creado, si GitHub lo dijo.
    pub created: Option<u32>,
}

/// Una línea del registro de acciones.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export, rename = "RemoteEntry")]
pub struct RemoteEntryDto {
    pub id: String,
    #[ts(type = "number")]
    pub at: i64,
    pub owner: String,
    pub repo: String,
    pub kind: RemoteActionKindDto,
    /// El número del PR o el identificador de la ejecución.
    pub target: Option<String>,
    pub outcome: RemoteOutcomeDto,
}

impl From<ActionEntry> for RemoteEntryDto {
    fn from(entry: ActionEntry) -> Self {
        Self {
            id: entry.id.to_string(),
            at: entry.at.0,
            owner: entry.owner,
            repo: entry.repo,
            kind: entry.kind.into(),
            target: entry.target.map(|target| target.to_string()),
            outcome: entry.outcome.into(),
        }
    }
}
