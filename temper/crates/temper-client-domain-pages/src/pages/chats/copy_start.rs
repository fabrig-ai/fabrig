//! Starting a chat in its own copy (temper/docs/design/client/pages/chat/README.md, 2).
use super::{Chats, Request, show_chat};
use crate::{
    Address, Limits, forge,
    owner::Owner,
    pages::{choice, composer},
};
use alloc::boxed::Box;
use jig_client::{Answered, Key, Outcome, Told, contract as c};
use skein_lib::{List, Queue};
use temper_client_protocol_wire::v1 as w;

#[derive(Debug)]
pub enum CopyRefusal {
    Work(Box<[u8]>),
    Core(c::Refusal),
}

impl Chats {
    #[expect(clippy::too_many_arguments, reason = "the account document supplies the preview’s default account")]
    pub(crate) fn start_copy(
        &mut self,
        limits: &Limits,
        me: &c::Me,
        project: u32,
        choice: &choice::Draft,
        accounts: Option<&c::Accounts>,
        serial: &mut u64,
        out: &mut Queue<Request>,
    ) {
        if composer::over(&self.words, self.beyond, me.words_bytes) == 0 {
            self.send_copy(limits, me, project, None, choice, accounts, serial, out);
        }
    }

    #[expect(clippy::too_many_arguments, reason = "suggestions share the copy start's choice and send state")]
    pub fn suggest(
        &mut self,
        limits: &Limits,
        me: &c::Me,
        project: u32,
        words: &[u8],
        choice: &choice::Draft,
        accounts: Option<&c::Accounts>,
        serial: &mut u64,
        out: &mut Queue<Request>,
    ) {
        if words.len() <= usize::try_from(temper_client_protocol_wire::CUE_BYTES).expect("cue bound fits") {
            self.send_copy(limits, me, project, Some(words), choice, accounts, serial, out);
        }
    }

    #[expect(clippy::too_many_arguments, reason = "one copy start for composer words and suggested words")]
    fn send_copy(
        &mut self,
        limits: &Limits,
        me: &c::Me,
        project: u32,
        suggestion: Option<&[u8]>,
        choice: &choice::Draft,
        accounts: Option<&c::Accounts>,
        serial: &mut u64,
        out: &mut Queue<Request>,
    ) {
        let words = suggestion.unwrap_or(&self.words);
        if self.start.is_some() {
            return;
        }
        let Some(key) = send(limits, me, project, words, choice, accounts, serial, out) else { return };
        self.start = Some(key);
        self.starting_copy = true;
        self.keep_words = suggestion.is_some();
        self.copy_refusal = None;
        self.refusal = None;
        self.outcome = None;
    }

    pub(crate) fn copy_told(
        &mut self,
        told: &Told,
        address: &Address,
        limits: &Limits,
        out: &mut Queue<Request>,
    ) -> bool {
        let Told::Answered { key, outcome } = told else { return false };
        if !self.starting_copy || self.start != Some(*key) {
            return false;
        }
        self.start = None;
        self.starting_copy = false;
        match answer(outcome, limits) {
            CopyStartAnswer::Started(task) => {
                self.opening = Some(task);
                if !self.keep_words {
                    self.words = Box::default();
                    self.beyond = 0;
                }
                show_chat(task, address, out);
            }
            CopyStartAnswer::Refused(why) => self.copy_refusal = Some(why),
            CopyStartAnswer::Other(outcome) => self.outcome = Some(outcome),
        }
        true
    }
}

/// The ordinary copy start's answer, whether the words came from a draft or a tour.
#[derive(Debug)]
pub enum CopyStartAnswer {
    Started(u64),
    Refused(CopyRefusal),
    Other(Outcome),
}

#[must_use]
pub fn answer(outcome: &Outcome, limits: &Limits) -> CopyStartAnswer {
    let answer = forge::findings::outcome(outcome, limits.forge);
    if let Some(w::Outcome::Started(started)) = answer {
        CopyStartAnswer::Started(started.task)
    } else if let Some(w::Outcome::Unread) = answer {
        CopyStartAnswer::Refused(CopyRefusal::Work(b"This project's .temper/ has not been read yet.".as_slice().into()))
    } else if let Some(w::Outcome::WorkRefused(why)) = answer {
        CopyStartAnswer::Refused(CopyRefusal::Work(why.words))
    } else if let Some(w::Outcome::CoreRefused(why)) = answer
        && let Ok(link) = jig_client_protocol_link::Limits::new(limits.client.domain, limits.client.exchanges)
        && let Some(why) = forge::family::core_refusal(&why.refusal, &link)
    {
        CopyStartAnswer::Refused(CopyRefusal::Core(why))
    } else if let Outcome::Answered(Answered::Family(_) | Answered::Jig(c::Answer::Done(_))) = outcome {
        CopyStartAnswer::Other(Outcome::Lost)
    } else {
        CopyStartAnswer::Other(outcome.clone())
    }
}

#[expect(clippy::too_many_arguments, reason = "copy starts share the page's keys and account choice")]
pub(in crate::pages) fn send(
    limits: &Limits,
    me: &c::Me,
    project: u32,
    words: &[u8],
    choice: &choice::Draft,
    accounts: Option<&c::Accounts>,
    serial: &mut u64,
    out: &mut Queue<Request>,
) -> Option<Key> {
    if !has_words(words) || !choice.valid(me) {
        return None;
    }
    let llm = work_llm(choice.start_choice(me, project, jig_client::shapes::CHAT, accounts));
    let work = w::StartChat {
        project,
        words: words.into(),
        budget: Some(w::WorkBudget::AsAllowed(w::WorkBudgetAllowed { cap: None })),
        deadline: None,
        llm,
        after: List::with_capacity(0),
    };
    let request = forge::findings::request(project, w::Request::StartChat(work), limits.forge)?;
    *serial = serial.checked_add(1).expect("page keys fit");
    let key = Key { asker: Owner::Pages.asker(), number: *serial };
    out.push(Request::Client(jig_client::Event::Send { key, name: None, request }));
    Some(key)
}

fn work_llm(choice: Option<c::LlmChoice>) -> Option<w::WorkLlm> {
    let choice = choice?;
    let main = choice.main?;
    Some(w::WorkLlm {
        model: Some(main.model.bytes().into()),
        effort: match &main.effort {
            Some(effort) => Some(effort.bytes().into()),
            None => None,
        },
        speed: match &main.speed {
            Some(speed) => Some(speed.bytes().into()),
            None => None,
        },
        account: choice.account,
    })
}

#[expect(clippy::disallowed_methods, reason = "the composer reads text for Unicode whitespace before submitting it")]
fn has_words(words: &[u8]) -> bool {
    let Ok(words) = core::str::from_utf8(words) else { return false };
    for character in words.chars() {
        if !character.is_whitespace() {
            return true;
        }
    }
    false
}
