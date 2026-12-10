//! The bounded manifest form (forge/setup/github.md, 1.1 and 1.5).
use super::given::{self, Given, Place, Refused};
use crate::plan::{self, Event, Need, Outcome, Stage, Why};
use alloc::boxed::Box;
use skein_forge::github as dialect;
use skein_lib::{Queue, Writer, usize_of};

/// The account that will own the App (forge/setup/github.md, 1.1).
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Target {
    Personal,
    Org(Box<[u8]>),
}

#[derive(Debug)]
struct Inputs {
    given: Given,
    target: Target,
    state: Box<[u8]>,
}
#[derive(Debug)]
enum Phase {
    Begin(Inputs),
    Ended,
}
/// One manifest form, using the App name given by the owner.
#[derive(Debug)]
pub struct Manifest {
    phase: Phase,
}
impl Manifest {
    /// Checks every input before copying it (forge/setup/github.md, 1.1 and 1.5).
    /// State is text here; the host binds its authority (5.7).
    pub fn new(given: &Given, target: &Target, state: &[u8]) -> Result<Self, Refused> {
        given::check(given)?;
        match target {
            Target::Personal => (),
            Target::Org(login) => {
                let bound = usize_of(given.limits.name_bytes);
                if login.is_empty() || login.len() > bound {
                    return Err(Refused { place: Place::Target, other: None });
                }
                for byte in login {
                    if !byte.is_ascii_alphanumeric() && *byte != b'-' {
                        return Err(Refused { place: Place::Target, other: None });
                    }
                }
            }
        }
        check_state(state)?;
        Ok(Self { phase: Phase::Begin(Inputs { given: given.clone(), target: target.clone(), state: state.into() }) })
    }
}

struct Form {
    target: Box<[u8]>,
    manifest: Box<[u8]>,
}

/// Pure form construction from checked inputs (forge/setup/github.md, 1.1 and 1.5).
/// Every intermediate and each form part is measured and capped before allocation.
fn form(given: &Given, target: &Target, state: &[u8]) -> Option<Form> {
    let bound = usize::try_from(given.limits.page_bytes).ok()?;
    let name = given.word.as_ref();
    if name.len() > usize::try_from(given.limits.name_bytes).ok()? {
        return None;
    }
    let hook_length = b"https://".len().checked_add(name.len())?.checked_add(b".invalid/".len())?;
    if hook_length > bound {
        return None;
    }
    let mut hook = Writer::new(hook_length);
    hook.put(b"https://").ok()?;
    hook.put(name).ok()?;
    hook.put(b".invalid/").ok()?;
    let hook = hook.finish();
    let json = dialect::setup::manifest(
        &dialect::setup::Values {
            name,
            url: &given.url,
            hook_url: &hook,
            redirect_url: &given.redirect_url,
            setup_url: &given.setup_url,
        },
        &skein_json::writer::Limits { depth: 2, length: given.limits.page_bytes },
    )
    .ok()?;
    let account = match target {
        Target::Personal => dialect::setup::Account::Person,
        Target::Org(login) => dialect::setup::Account::Organization(login),
    };
    let target = dialect::setup::form_target(&given.web, &account, state, given.limits.page_bytes)?;
    Some(Form { target, manifest: json })
}
fn stop(forge: u16) -> Need {
    plan::stop(forge, Stage::App, b"manifest", Why::Unexpected)
}
/// Consumes one event, emitting its next need.
/// Terminal machines ignore every later event.
pub fn step(machine: &mut Manifest, event: Event, out: &mut Queue<Need>) {
    let phase = core::mem::replace(&mut machine.phase, Phase::Ended);
    let need = match phase {
        Phase::Begin(inputs) => match event.begin() {
            Ok(()) => match form(&inputs.given, &inputs.target, &inputs.state) {
                Some(Form { target, manifest }) => {
                    Need::Done(Outcome::Manifest { state: inputs.state, target, manifest })
                }
                None => stop(inputs.given.forge),
            },
            Err(_) => stop(inputs.given.forge),
        },
        Phase::Ended => return,
    };
    out.push(need);
}

/// The host state spelling shared by pages and links (forge/setup/github.md, 1.7).
pub(crate) fn check_state(state: &[u8]) -> Result<(), Refused> {
    if state.len() != 32 {
        return Err(Refused { place: Place::State, other: None });
    }
    for byte in state {
        if !byte.is_ascii_digit() && !(b'a'..=b'f').contains(byte) {
            return Err(Refused { place: Place::State, other: None });
        }
    }
    Ok(())
}
