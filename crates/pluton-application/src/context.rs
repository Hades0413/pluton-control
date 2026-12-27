//! Quién pide qué. Hoy siempre es el usuario local; las firmas ya admiten más.

use pluton_domain::id::AccountId;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct UserId(pub String);

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ProfileId(pub String);

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Context {
    pub user: UserId,
    /// `None`: todas las cuentas.
    pub account: Option<AccountId>,
    pub profile: ProfileId,
}

impl Context {
    /// Usuario y perfil locales, con todas las cuentas.
    #[must_use]
    pub fn local() -> Self {
        Self {
            user: UserId("local".to_owned()),
            account: None,
            profile: ProfileId("default".to_owned()),
        }
    }

    /// El mismo contexto limitado a una cuenta.
    #[must_use]
    pub fn for_account(mut self, account: AccountId) -> Self {
        self.account = Some(account);
        self
    }
}
