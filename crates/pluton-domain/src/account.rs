//! Cuentas: un token por propietario.

use crate::access::AccessState;
use crate::id::AccountId;
use crate::time::{Timestamp, days};

/// Con menos de esto para caducar, el token aparece en «Hoy».
pub const TOKEN_EXPIRY_WARNING: std::time::Duration = days(14);

/// Los tokens de GitHub no pasan de 255 caracteres.
pub const MAX_TOKEN_LENGTH: usize = 255;

/// Prefijos de los tokens de GitHub.
const TOKEN_PREFIXES: [&str; 6] = ["ghp_", "gho_", "ghu_", "ghs_", "ghr_", "github_pat_"];

/// Algo con forma de token: no debe repetirse en ningún mensaje.
#[must_use]
pub fn looks_like_token(text: &str) -> bool {
    TOKEN_PREFIXES.iter().any(|prefix| text.contains(prefix))
}

/// GitHub solo admite letras, cifras y guiones; los usuarios gestionados por empresa, además, `_`.
#[must_use]
pub fn is_owner_name(owner: &str) -> bool {
    !looks_like_token(owner)
        && (1..=39).contains(&owner.len())
        && owner
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
}

/// Una sola palabra ASCII visible, de longitud admisible. No dice si el token vale.
#[must_use]
pub fn is_token_shaped(token: &str) -> bool {
    (1..=MAX_TOKEN_LENGTH).contains(&token.len()) && token.bytes().all(|b| b.is_ascii_graphic())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OwnerType {
    User,
    Organization,
}

/// Propietario configurado. El token no está aquí: vive en el llavero.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Account {
    pub id: AccountId,
    pub owner: String,
    pub owner_type: OwnerType,
    pub expires_at: Option<Timestamp>,
    pub access: AccessState,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenIssue {
    PendingApproval,
    /// Caduca en menos de 14 días, o ya caducó.
    Expiring {
        expires_at: Timestamp,
    },
    /// GitHub ya no lo acepta: sus datos dejan de actualizarse.
    Rejected,
}

impl Account {
    /// Motivo por el que el token pide atención, si lo hay. La aprobación pendiente va primero.
    #[must_use]
    pub fn token_issue(&self, now: Timestamp) -> Option<TokenIssue> {
        if self.access == AccessState::PendingApproval {
            return Some(TokenIssue::PendingApproval);
        }
        let expiring = self
            .expires_at
            .filter(|expires_at| expires_at.since(now) < TOKEN_EXPIRY_WARNING)
            .map(|expires_at| TokenIssue::Expiring { expires_at });
        // Caducado se dice como tal; rechazado sin estarlo, es otra cosa.
        let expired = self.expires_at.is_some_and(|expires_at| expires_at <= now);
        if self.access == AccessState::Unauthorized && !expired {
            return Some(TokenIssue::Rejected);
        }
        expiring
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Account, OwnerType, TOKEN_EXPIRY_WARNING, TokenIssue, is_owner_name, is_token_shaped,
    };
    use crate::access::AccessState;
    use crate::id::AccountId;
    use crate::time::Timestamp;

    const NOW: Timestamp = Timestamp(1_000_000);

    fn account(access: AccessState, expires_in: Option<i64>) -> Account {
        Account {
            id: AccountId(1),
            owner: "example-user".to_owned(),
            owner_type: OwnerType::User,
            expires_at: expires_in.map(|secs| Timestamp(NOW.0 + secs)),
            access,
        }
    }

    fn two_weeks() -> i64 {
        i64::try_from(TOKEN_EXPIRY_WARNING.as_secs()).unwrap()
    }

    #[test]
    fn owners_and_tokens_have_a_shape() {
        assert!(is_owner_name("example-org_1"));
        for owner in ["", "a b", "a/b", "ghp_abc", &"a".repeat(40)] {
            assert!(!is_owner_name(owner), "{owner}");
        }
        assert!(is_token_shaped("github_pat_example"));
        for token in ["", "two words", "tokén", "a\n", &"a".repeat(256)] {
            assert!(!is_token_shaped(token));
        }
    }

    #[test]
    fn warns_only_below_fourteen_days() {
        let limit = two_weeks();

        assert_eq!(
            account(AccessState::Granted, Some(limit)).token_issue(NOW),
            None
        );
        assert!(matches!(
            account(AccessState::Granted, Some(limit - 1)).token_issue(NOW),
            Some(TokenIssue::Expiring { .. })
        ));
    }

    #[test]
    fn an_expired_token_still_warns() {
        assert!(matches!(
            account(AccessState::Unauthorized, Some(-5)).token_issue(NOW),
            Some(TokenIssue::Expiring { .. })
        ));
    }

    #[test]
    fn pending_approval_wins() {
        assert_eq!(
            account(AccessState::PendingApproval, Some(1)).token_issue(NOW),
            Some(TokenIssue::PendingApproval)
        );
    }

    #[test]
    fn a_token_without_expiry_does_not_warn() {
        assert_eq!(account(AccessState::Granted, None).token_issue(NOW), None);
    }
}
