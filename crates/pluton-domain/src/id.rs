//! Identificadores tipados. Son los de GitHub, de 64 bits.

macro_rules! ids {
    ($($(#[$doc:meta])* $name:ident),+ $(,)?) => {
        $(
            $(#[$doc])*
            #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
            pub struct $name(pub u64);
        )+
    };
}

ids!(AccountId, RepoId, PullRequestId, RunId, JobId, DeploymentId,);
