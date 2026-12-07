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
        if self.start.is_some() || !has_words(words) || !choice.valid(me) {
            return;
        }
        let llm = match choice.start_choice(me, project, jig_client::shapes::CHAT, accounts) {
            Some(choice) => Some(w::WorkLlm {
                model: Some(choice.main.model.bytes().into()),
                effort: match &choice.main.effort {
                    Some(effort) => Some(effort.bytes().into()),
                    None => None,
                },
                speed: match &choice.main.speed {
                    Some(speed) => Some(speed.bytes().into()),
                    None => None,
                },
                account: choice.account,
            }),
            None => None,
        };
        let work = w::StartChat {
            project,
            words: words.into(),
            budget: Some(w::WorkBudget::AsAllowed(w::WorkBudgetAllowed { cap: None })),
            deadline: None,
            llm,
            after: List::with_capacity(0),
        };
        let Some(request) = forge::findings::request(project, w::Request::StartChat(work), limits.forge) else {
            return;
        };
        *serial = serial.checked_add(1).expect("page keys fit");
        let key = Key { asker: Owner::Pages.asker(), number: *serial };
        self.start = Some(key);
        self.starting_copy = true;
        self.keep_words = suggestion.is_some();
        self.copy_refusal = None;
        self.refusal = None;
        self.outcome = None;
        out.push(Request::Client(jig_client::Event::Send { key, name: None, request }));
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
        let answer = forge::findings::outcome(outcome, limits.forge);
        if let Some(w::Outcome::Started(started)) = answer {
            self.opening = Some(started.task);
            if !self.keep_words {
                self.words = Box::default();
                self.beyond = 0;
            }
            show_chat(started.task, address, out);
        } else if let Some(w::Outcome::Unread) = answer {
            self.copy_refusal =
                Some(CopyRefusal::Work(b"This project's .temper/ has not been read yet.".as_slice().into()));
        } else if let Some(w::Outcome::WorkRefused(why)) = answer {
            self.copy_refusal = Some(CopyRefusal::Work(why.words));
        } else if let Some(w::Outcome::CoreRefused(why)) = answer
            && let Ok(link) = jig_client_protocol_link::Limits::new(limits.client.domain, limits.client.exchanges)
            && let Some(why) = forge::family::core_refusal(&why.refusal, &link)
        {
            self.copy_refusal = Some(CopyRefusal::Core(why));
        } else if let Outcome::Answered(Answered::Family(_) | Answered::Jig(c::Answer::Done(_))) = outcome {
            self.outcome = Some(Outcome::Lost);
        } else {
            self.outcome = Some(outcome.clone());
        }
        true
    }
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
