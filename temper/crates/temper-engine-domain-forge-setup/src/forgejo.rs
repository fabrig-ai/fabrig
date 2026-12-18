//! What a connected Forgejo's pasted tokens are, the words Check stops with, and how an admin's failure maps.
//!
//! The routing reads the carried bytes and hands the pasted items to the coordinator; the values stay with it.
use alloc::boxed::Box;
use skein_forge_setup::reconcile::{Failure, Stage, Why};
use skein_lib::{List, Secret, Writer};
use temper_engine_domain_forge_vocabulary::{AdminStop, AdoptionRefusal, SetupStage};
use temper_protocol_records::Item;

/// The longest words a stop gives, the bot's login cut to fit.
const STOP_BYTES: usize = 256;

/// The tokens a paste carries: both the API and the git token, or, when replacing, either; the webhook secret
/// beside them. The words say why the bundle is refused.
///
/// # Errors
/// The words of why the bundle is no Forgejo's tokens.
#[expect(clippy::type_complexity, reason = "the bundle keeps the codec item list and the refusal words")]
pub fn pasted_tokens(bytes: &[u8], replacing: bool) -> Result<Box<[(u16, Secret)]>, &'static [u8]> {
    let invalid = b"the pasted values are not a Forgejo's tokens".as_slice();
    let items = match temper_protocol_records::decode_pasted(bytes) {
        Ok(items) => items,
        Err(temper_protocol_records::PastedError::Version) => {
            return Err(temper_protocol_records::PastedError::Version.message());
        }
        Err(temper_protocol_records::PastedError::Unreadable) => return Err(invalid),
    };
    let (mut api, mut git) = (false, false);
    for (code, value) in &items {
        if value.expose().is_empty() {
            return Err(invalid);
        }
        match code {
            2 => api = true,
            3 => git = true,
            5 => {}
            _ => return Err(invalid),
        }
    }
    if (api && git) || (replacing && (api || git)) { Ok(items) } else { Err(invalid) }
}

/// The items a checked bundle holds, in the bundle's order.
#[must_use]
pub fn pasted_items(tokens: &[(u16, Secret)]) -> Box<[Item]> {
    let mut items = List::with_capacity(u32::try_from(tokens.len()).expect("bounded bundle"));
    for (code, _) in tokens {
        let item = match code {
            2 => Item::ApiToken,
            3 => Item::GitToken,
            5 => Item::WebhookSecret,
            _ => continue,
        };
        items.push(item).expect("one item per token");
    }
    items.into_boxed()
}

/// Check's token failures use the connected Forgejo's words; `bot` is the login the forge's records hold.
#[must_use]
pub fn stop_words(bot: Option<&[u8]>, failure: &Failure) -> Option<Box<[u8]>> {
    let words = match (failure.subject.as_ref(), failure.why) {
        (b"git", Why::OtherUser) => b"the git token answers as another user than the API token".as_slice(),
        (b"api", Why::OtherUser) => {
            let bot = bot?;
            let prefix = b"the tokens answer as another user than ";
            let suffix = b", this forge's: connect that user as a new forge";
            let fixed = prefix.len().checked_add(suffix.len()).expect("stop framing");
            let room = STOP_BYTES.checked_sub(fixed).expect("stop login room");
            let login = skein_lib::bytes::utf8_prefix(bot, room);
            let mut writer = Writer::new(fixed.checked_add(login.len()).expect("bounded stop"));
            writer.put(prefix).expect("measured stop");
            writer.put(login).expect("measured stop");
            writer.put(suffix).expect("measured stop");
            return Some(writer.finish());
        }
        (b"api", Why::BotIsAdmin) => b"the API token is a site admin's: give the tokens of a user that is not one",
        (b"api", Why::Refused(_)) => b"Forgejo refused the API token",
        (b"git", Why::Refused(_)) => b"Forgejo refused the git token",
        _ => return None,
    };
    Some(Box::from(words))
}

/// What an admin's failed Connect tells the root: the failures the person can mend, the others as `Other`.
#[must_use]
pub const fn admin_stop(failure: &Failure) -> AdminStop {
    match failure.why {
        Why::NotAdmin => AdminStop::NotAdmin,
        Why::Refused(status) => AdminStop::Refused {
            status,
            stage: match failure.step {
                Stage::Admin | Stage::Person => SetupStage::Admin,
                Stage::Bot => SetupStage::Bot,
                Stage::Token => SetupStage::Token,
                Stage::Org => SetupStage::Org,
                Stage::Repository => SetupStage::Repository,
                Stage::File => SetupStage::File,
                Stage::App => SetupStage::App,
                Stage::Installation => SetupStage::Installation,
                Stage::State => SetupStage::State,
            },
        },
        Why::Unmarked => AdminStop::Unmarked,
        Why::Missing
        | Why::BotIsAdmin
        | Why::OtherUser
        | Why::OtherApp
        | Why::Unknown
        | Why::Busy
        | Why::Crowded
        | Why::Down
        | Why::Unexpected
        | Why::Taken
        | Why::Empty
        | Why::TimedOut
        | Why::KeyForm => AdminStop::Other,
    }
}

/// What a failed access check tells the person: the step disambiguates a repository that is missing from one that
/// is refused.
#[must_use]
pub const fn access_failure(step: Stage, why: Why) -> AdoptionRefusal {
    if let Stage::Admin = step {
        return AdoptionRefusal::NoAccess;
    }
    match why {
        Why::Missing if is_repository(step) => AdoptionRefusal::NotFound,
        Why::Refused(_) if is_repository(step) => AdoptionRefusal::NoAccess,
        Why::Down | Why::TimedOut => AdoptionRefusal::Unreachable,
        Why::Busy => AdoptionRefusal::InFlight,
        Why::Missing
        | Why::Refused(_)
        | Why::NotAdmin
        | Why::BotIsAdmin
        | Why::OtherUser
        | Why::OtherApp
        | Why::Unmarked
        | Why::Unknown
        | Why::Crowded
        | Why::Unexpected
        | Why::Taken
        | Why::Empty
        | Why::KeyForm => AdoptionRefusal::InvalidAnswer,
    }
}

const fn is_repository(step: Stage) -> bool {
    match step {
        Stage::Repository => true,
        Stage::Admin
        | Stage::Person
        | Stage::Bot
        | Stage::Token
        | Stage::Org
        | Stage::File
        | Stage::App
        | Stage::Installation
        | Stage::State => false,
    }
}
