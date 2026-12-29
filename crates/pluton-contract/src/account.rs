use pluton_domain::access::AccessState;
use pluton_domain::account::{Account, OwnerType, TokenIssue};
use pluton_domain::preferences::HiddenOwners;
use serde::Serialize;
use ts_rs::TS;

mirror_enum!(OwnerTypeDto as "OwnerType" from OwnerType { User, Organization });
mirror_enum!(AccessStateDto as "AccessState" from AccessState {
    Granted, PendingApproval, Unauthorized, KeyringLocked,
});

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "Account")]
pub struct AccountDto {
    pub id: String,
    pub owner: String,
    pub owner_type: OwnerTypeDto,
    #[ts(type = "number | null")]
    pub expires_at: Option<i64>,
    pub access: AccessStateDto,
    /// Oculto en las preferencias: ni se muestra ni se sincroniza.
    pub hidden: bool,
}

impl AccountDto {
    #[must_use]
    pub fn new(account: Account, hidden: &HiddenOwners) -> Self {
        Self {
            hidden: hidden.contains(&account.owner),
            id: account.id.0.to_string(),
            owner: account.owner,
            owner_type: account.owner_type.into(),
            expires_at: account.expires_at.map(|at| at.0),
            access: account.access.into(),
        }
    }
}

/// Por qué un token pide atención.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export, rename = "TokenIssue")]
pub enum TokenIssueDto {
    PendingApproval,
    Expiring {
        #[ts(type = "number")]
        expires_at: i64,
    },
    Rejected,
}

impl From<TokenIssue> for TokenIssueDto {
    fn from(issue: TokenIssue) -> Self {
        match issue {
            TokenIssue::PendingApproval => Self::PendingApproval,
            TokenIssue::Rejected => Self::Rejected,
            TokenIssue::Expiring { expires_at } => Self::Expiring {
                expires_at: expires_at.0,
            },
        }
    }
}
