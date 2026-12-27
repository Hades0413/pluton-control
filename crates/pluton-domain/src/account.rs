//! Cuentas: un token por propietario.

use crate::access::AccessState;
use crate::id::AccountId;
use crate::time::{Timestamp, days};

/// Con menos de esto para caducar, el token aparece en «Hoy».
pub const TOKEN_EXPIRY_WARNING: std::time::Duration = days(14);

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
}

impl Account {
    /// Motivo por el que el token pide atención, si lo hay. La aprobación pendiente va primero.
    #[must_use]
    pub fn token_issue(&self, now: Timestamp) -> Option<TokenIssue> {
        if self.access == AccessState::PendingApproval {
            return Some(TokenIssue::PendingApproval);
        }
        self.expires_at
            .filter(|expires_at| expires_at.since(now) < TOKEN_EXPIRY_WARNING)
            .map(|expires_at| TokenIssue::Expiring { expires_at })
    }
}

#[cfg(test)]
mod tests {
    use super::{Account, OwnerType, TOKEN_EXPIRY_WARNING, TokenIssue};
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
