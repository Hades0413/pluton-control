//! Estados de acceso: «sin permiso», «no disponible» y «cero» no son lo mismo.

/// Situación del token de una cuenta.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccessState {
    Granted,
    /// La organización aún no ha aprobado el token: solo se ve lo público.
    PendingApproval,
    /// El token no vale (revocado o caducado).
    Unauthorized,
    KeyringLocked,
}

/// Un dato que puede no conocerse. Un cero real es `Known(0)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Availability<T> {
    Known(T),
    /// El token no tiene permiso.
    NoPermission,
    /// La función no existe o está desactivada en el repositorio.
    Unavailable,
    /// Todavía no se ha consultado.
    NotSynced,
}

impl<T> Availability<T> {
    pub fn map<U>(self, f: impl FnOnce(T) -> U) -> Availability<U> {
        match self {
            Self::Known(value) => Availability::Known(f(value)),
            Self::NoPermission => Availability::NoPermission,
            Self::Unavailable => Availability::Unavailable,
            Self::NotSynced => Availability::NotSynced,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Availability;

    #[test]
    fn zero_is_different_from_not_knowing() {
        let zero: Availability<u32> = Availability::Known(0);

        for unknown in [
            Availability::NoPermission,
            Availability::Unavailable,
            Availability::NotSynced,
        ] {
            assert_ne!(zero, unknown);
        }
    }

    #[test]
    fn map_only_touches_known_values() {
        let double = |a: Availability<u32>| a.map(|n| n * 2);

        assert_eq!(double(Availability::Known(2)), Availability::Known(4));
        assert_eq!(
            double(Availability::NoPermission),
            Availability::NoPermission
        );
        assert_eq!(double(Availability::Unavailable), Availability::Unavailable);
        assert_eq!(double(Availability::NotSynced), Availability::NotSynced);
    }
}
