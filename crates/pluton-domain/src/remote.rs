//! Lo que la persona puede hacer **en GitHub** desde la aplicación. Es una lista cerrada: añadir algo aquí es una
//! decisión (ADR-0008), no un detalle. No hay borrar, ni forzar, ni saltarse la protección de una rama.

use crate::detail::{MergeState, Mergeable, PullState};
use crate::git::names::is_ref_name;
use crate::id::RunId;
use crate::mask::known_credential;
use crate::time::Timestamp;

/// Los topes de GitHub.
pub const MAX_TITLE: usize = 256;
pub const MAX_BODY: usize = 65_536;
/// Acciones que se recuerdan; las más antiguas se olvidan.
pub const MAX_ENTRIES: usize = 300;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MergeMethod {
    Merge,
    Squash,
    Rebase,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Approve,
    RequestChanges,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RemoteAction {
    /// `head` es el commit que la persona tenía delante: si la rama ha cambiado, no se fusiona.
    Merge {
        number: u32,
        method: MergeMethod,
        head: String,
        /// Y la rama en la que se dijo que entraría.
        base: String,
    },
    Review {
        number: u32,
        verdict: Verdict,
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
        run: RunId,
        only_failed: bool,
    },
    Cancel {
        run: RunId,
    },
}

/// Por qué no se llega a enviar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unsendable {
    /// Falta algo, es demasiado largo o no tiene la forma que debe.
    Invalid,
    /// Lo escrito lleva una credencial, y se iba a publicar.
    Credential,
}

fn is_sha(text: &str) -> bool {
    matches!(text.len(), 40 | 64) && text.bytes().all(|byte| byte.is_ascii_hexdigit())
}

impl RemoteAction {
    #[must_use]
    pub fn kind(&self) -> ActionKind {
        match self {
            Self::Merge { .. } => ActionKind::Merge,
            Self::Review {
                verdict: Verdict::Approve,
                ..
            } => ActionKind::Approve,
            Self::Review { .. } => ActionKind::RequestChanges,
            Self::Comment { .. } => ActionKind::Comment,
            Self::Close { .. } => ActionKind::Close,
            Self::Reopen { .. } => ActionKind::Reopen,
            Self::Create { .. } => ActionKind::Create,
            Self::Rerun { .. } => ActionKind::Rerun,
            Self::Cancel { .. } => ActionKind::Cancel,
        }
    }

    /// El PR o la ejecución. Al crear, todavía no hay número.
    #[must_use]
    pub fn target(&self) -> Option<u64> {
        match self {
            Self::Merge { number, .. }
            | Self::Review { number, .. }
            | Self::Comment { number, .. }
            | Self::Close { number }
            | Self::Reopen { number } => Some(u64::from(*number)),
            Self::Rerun { run, .. } | Self::Cancel { run } => Some(run.0),
            Self::Create { .. } => None,
        }
    }

    #[must_use]
    pub fn pull(&self) -> Option<u32> {
        match self {
            Self::Merge { number, .. }
            | Self::Review { number, .. }
            | Self::Comment { number, .. }
            | Self::Close { number }
            | Self::Reopen { number } => Some(*number),
            Self::Create { .. } | Self::Rerun { .. } | Self::Cancel { .. } => None,
        }
    }

    /// El commit que tiene que seguir siendo el último de la rama: se fusiona o responde lo que se ha visto.
    #[must_use]
    pub fn expected_head(&self) -> Option<(u32, &str)> {
        match self {
            Self::Merge { number, head, .. } | Self::Review { number, head, .. } => {
                Some((*number, head))
            }
            _ => None,
        }
    }

    /// # Errors
    ///
    /// Si no se debe enviar tal como está.
    pub fn check(&self) -> Result<(), Unsendable> {
        let (texts, valid): (&[&String], bool) = match self {
            Self::Merge {
                number, head, base, ..
            } => (&[], *number > 0 && is_sha(head) && is_ref_name(base)),
            Self::Review {
                number,
                verdict,
                body,
                head,
            } => (
                &[body],
                *number > 0
                    && is_sha(head)
                    // GitHub exige decir qué hay que cambiar.
                    && (*verdict == Verdict::Approve || !body.trim().is_empty()),
            ),
            Self::Comment { number, body } => (&[body], *number > 0 && !body.trim().is_empty()),
            Self::Close { number } | Self::Reopen { number } => (&[], *number > 0),
            Self::Create {
                title,
                body,
                head,
                base,
                commit,
                ..
            } => (
                &[title, body],
                !title.trim().is_empty()
                    && title.chars().count() <= MAX_TITLE
                    && !title.contains(['\n', '\r'])
                    && is_sha(commit)
                    && is_ref_name(head)
                    && is_ref_name(base)
                    && head != base,
            ),
            Self::Rerun { run, .. } | Self::Cancel { run } => (&[], run.0 > 0),
        };
        if !valid || texts.iter().any(|text| text.chars().count() > MAX_BODY) {
            return Err(Unsendable::Invalid);
        }
        if texts.iter().any(|text| text.lines().any(known_credential)) {
            return Err(Unsendable::Credential);
        }
        Ok(())
    }
}

/// Un PR recién leído, para decidir si se puede tocar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PullNow {
    pub head: String,
    pub base: String,
    pub state: PullState,
    pub draft: bool,
    pub mergeable: Mergeable,
    pub merge_state: MergeState,
}

impl PullNow {
    /// Solo con todo en orden: abierto, sin conflictos, al día y con las comprobaciones en verde. GitHub dejaría a un
    /// administrador saltarse la protección de la rama; la aplicación, no.
    #[must_use]
    pub fn can_merge(&self) -> bool {
        self.state == PullState::Open
            && !self.draft
            && self.mergeable == Mergeable::Yes
            && matches!(self.merge_state, MergeState::Clean | MergeState::HasHooks)
    }
}

/// Si el token deja escribir.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenWrites {
    Yes,
    No,
    /// GitHub solo lo dice de los tokens clásicos: con los demás se sabe al intentarlo.
    Unknown,
}

/// Qué se puede hacer en un repositorio.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemotePowers {
    pub token: TokenWrites,
    /// La persona tiene permiso de escritura en el repositorio.
    pub push: bool,
    /// Las formas de fusionar que admite el repositorio.
    pub methods: Vec<MergeMethod>,
    /// Es de trabajo o de cliente y no se ha activado actuar en ellos.
    pub label_locked: bool,
}

/// Qué se hizo, sin sus textos.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActionKind {
    Merge,
    Approve,
    RequestChanges,
    Comment,
    Close,
    Reopen,
    Create,
    Rerun,
    Cancel,
}

impl ActionKind {
    pub const ALL: [Self; 9] = [
        Self::Merge,
        Self::Approve,
        Self::RequestChanges,
        Self::Comment,
        Self::Close,
        Self::Reopen,
        Self::Create,
        Self::Rerun,
        Self::Cancel,
    ];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActionOutcome {
    /// Se envió y no se sabe cómo acabó: se cortó la conexión o se cerró la aplicación.
    Uncertain,
    Done,
    Refused,
    /// No llegó a mirarse: sin conexión o con las peticiones agotadas.
    NotSent,
}

/// Una línea del registro de acciones: qué, dónde, cuándo y cómo acabó. Nunca lo que se escribió.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActionEntry {
    pub id: u64,
    pub at: Timestamp,
    pub owner: String,
    pub repo: String,
    pub kind: ActionKind,
    pub target: Option<u64>,
    pub outcome: ActionOutcome,
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEAD: &str = "0123456789abcdef0123456789abcdef01234567";

    fn ready() -> PullNow {
        PullNow {
            head: HEAD.to_owned(),
            base: "main".to_owned(),
            state: PullState::Open,
            draft: false,
            mergeable: Mergeable::Yes,
            merge_state: MergeState::Clean,
        }
    }

    fn create(title: &str, body: &str, head: &str, base: &str) -> RemoteAction {
        RemoteAction::Create {
            title: title.to_owned(),
            body: body.to_owned(),
            head: head.to_owned(),
            base: base.to_owned(),
            commit: HEAD.to_owned(),
            draft: false,
        }
    }

    #[test]
    fn only_a_green_and_unprotected_pull_can_be_merged() {
        assert!(ready().can_merge());
        for state in [
            MergeState::Dirty,
            MergeState::Blocked,
            MergeState::Behind,
            MergeState::Unstable,
            MergeState::Draft,
            MergeState::Unknown,
        ] {
            let pull = PullNow {
                merge_state: state,
                ..ready()
            };
            assert!(!pull.can_merge(), "{state:?}");
        }
        for mergeable in [Mergeable::No, Mergeable::Unknown] {
            assert!(
                !PullNow {
                    mergeable,
                    ..ready()
                }
                .can_merge()
            );
        }
        for state in [PullState::Closed, PullState::Merged] {
            assert!(!PullNow { state, ..ready() }.can_merge());
        }
        assert!(
            !PullNow {
                draft: true,
                ..ready()
            }
            .can_merge()
        );
    }

    #[test]
    fn nothing_is_sent_without_what_github_needs() {
        let merge = |head: &str| RemoteAction::Merge {
            number: 1,
            method: MergeMethod::Squash,
            head: head.to_owned(),
            base: "main".to_owned(),
        };
        assert_eq!(merge(HEAD).check(), Ok(()));
        assert_eq!(merge("main").check(), Err(Unsendable::Invalid));
        let review = |verdict, body: &str| RemoteAction::Review {
            number: 1,
            verdict,
            body: body.to_owned(),
            head: HEAD.to_owned(),
        };
        assert_eq!(review(Verdict::Approve, "").check(), Ok(()));
        assert_eq!(
            review(Verdict::RequestChanges, " ").check(),
            Err(Unsendable::Invalid)
        );
        assert_eq!(create("Título", "", "feature/x", "main").check(), Ok(()));
        for wrong in [
            create(" ", "", "feature/x", "main"),
            create("a\nb", "", "feature/x", "main"),
            create("a", "", "main", "main"),
            create("a", "", "--help", "main"),
            create("a", "", "other:branch", "main"),
            create(&"a".repeat(MAX_TITLE + 1), "", "feature/x", "main"),
            create("a", &"a".repeat(MAX_BODY + 1), "feature/x", "main"),
        ] {
            assert_eq!(wrong.check(), Err(Unsendable::Invalid));
        }
    }

    #[test]
    fn a_credential_is_never_published() {
        let key = format!("ghp_{}", "a1B2".repeat(9));
        let comment = RemoteAction::Comment {
            number: 1,
            body: format!("prueba\ncon {key}"),
        };
        assert_eq!(comment.check(), Err(Unsendable::Credential));
        assert_eq!(
            create("a", &key, "feature/x", "main").check(),
            Err(Unsendable::Credential)
        );
    }
}
