//! A chat's offers beyond the plain accept: what its next offers commit, and an accept the page refuses, with the
//! words it gives.
use crate::D;
use crate::palette::HOME;
use temper_engine_domain as engine;
use temper_engine_domain_forge as forge_top;
use temper_engine_domain_forge::LandRefusal;

impl D {
    /// What the chat's run commits for its offers from now on, in place of what it was asked (`Ask::file`): an
    /// agent that has more edits to offer.
    pub fn chat_edits(&mut self, chat: u64, files: &[(&'static str, &'static str)]) {
        self.chat_files(chat, files.to_vec());
    }

    /// The person accepts the chat's offer as `accept_offer` does; where the page refuses it, the refusal's words
    /// come back, and the offer stands as it was.
    pub fn try_accept_offer(&mut self, chat: u64, offer: u32) -> Result<u64, String> {
        let project = self.projects.get(&chat).copied().unwrap_or(HOME);
        let key = self.next_key();
        let call = forge_top::AcceptOffer { project, task: chat, offer, budget: forge_top::OpenBudget::AsAllowed };
        let application = engine::Application::AcceptOffer(call);
        let answer =
            temper_engine_domain_world::starting::application(&mut self.world, key, u64::from(key), application);
        match answer {
            engine::ApplicationAnswer::Adopt(forge_top::ApplicationOutcome::LandRefused { reason, .. }) => {
                Err(refusal_words(&reason))
            }
            engine::ApplicationAnswer::Adopt(forge_top::ApplicationOutcome::OfferStarted { task, .. }) => {
                if let Some(files) = self.files.get(&chat).cloned() {
                    self.files.insert(task, files);
                }
                self.projects.insert(task, project);
                Ok(task)
            }
            engine::ApplicationAnswer::Adopt(forge_top::ApplicationOutcome::OfferLanding { task }) => Ok(task),
            other => panic!("the offer {offer} of chat {chat} neither started nor was refused: {other:?}"),
        }
    }
}

/// The words a refused accept gives.
fn refusal_words(reason: &LandRefusal) -> String {
    match reason {
        LandRefusal::NoCopy => "the chat has no copy".into(),
        LandRefusal::Ended => "the chat has ended".into(),
        LandRefusal::NotRequester { person } => format!("the chat is not person {person}'s"),
        LandRefusal::NoOffer => "the chat has no such offer".into(),
        LandRefusal::Superseded { newest } => format!("the offer is superseded by offer {newest}"),
        LandRefusal::Retired => "the offer is retired".into(),
        LandRefusal::Landed => "the offer has landed".into(),
        LandRefusal::Busy { change } => format!("change {change} is busy"),
        LandRefusal::HeadMoved { change } => format!("the head of change {change} has moved"),
        LandRefusal::WayNotExit { way, exits, again } => {
            let exits: Vec<_> = exits.iter().map(|exit| String::from_utf8_lossy(exit).into_owned()).collect();
            let again = again.map_or_else(String::new, |offer| format!("; offered again as offer {offer}"));
            format!("{} is no longer an exit; the exits are {}{again}", String::from_utf8_lossy(way), exits.join(", "))
        }
        LandRefusal::RecipeChanged { way, again, .. } => {
            let again = again.map_or_else(String::new, |offer| format!("; offered again as offer {offer}"));
            format!("the way {} changed since the offer{again}", String::from_utf8_lossy(way))
        }
        LandRefusal::DelegateNotAccepted => "the offer's work is not accepted".into(),
        LandRefusal::Started { task } => format!("the offer started task {task}"),
        LandRefusal::Words { words } => String::from_utf8_lossy(words).into_owned(),
        LandRefusal::Landing { task } => format!("the offer's landing is task {task}"),
        LandRefusal::NotLanded => "the offer has not landed".into(),
    }
}
