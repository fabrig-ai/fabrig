//! The table names clients say (client/domain/contract/answers.md, 1).
use crate::FullTable;

impl FullTable {
    #[must_use]
    pub const fn phrase(self) -> &'static str {
        match self {
            Self::SignInExchanges => "this sign-in's requests in flight",
            Self::Exchanges => "the engine's requests in flight",
            Self::Carried => "the engine's carried values in flight",
            Self::Mints => "the sign-ins being made",
            Self::PendingKeys => "the requests being decided",
            Self::CreationFlights => "the tasks being made",
            Self::Waiters => "the requests waiting on one key",
            Self::KeySources => "the key sources",
            Self::KeyAdoptions => "the keys waiting to be adopted",
        }
    }
}
