//! A charter's documents and a chat's: the files its runs' briefs carry, and the ones a chat saves and hands on.
//!
//! The owner names a stock charter's documents by changing its setting, as `temper settings` does; each run of
//! the charter afterwards is briefed with the file as the branch's head has it. A chat saves its documents as
//! its designer does, and an offer of the chat hands them on to the work it starts.
use crate::D;
use crate::agents::charters;
use jig_domain_authority as authority;
use jig_domain_core::Document;
use jig_domain_core::reads::{Answer, Read};
use jig_domain_core::settings as core_settings;
use temper_engine_domain_world::forge_routes::Until;
use temper_engine_domain_world::kinds;

/// The forge the home repository is served from, as a document names it.
const FORGE: &[u8] = b"forge.example";

impl D {
    /// The owner sets the documents of the stock charter `charter`, as (repository "owner/name", path, heading):
    /// the files of the repository's `main` that its runs are briefed with, in this order. A heading names the part
    /// of the file under it alone.
    pub fn charter_documents(&mut self, charter: &str, documents: &[(&str, &str, Option<&str>)]) {
        let number = charters()
            .iter()
            .find_map(|(number, name)| (name.as_ref() == charter.as_bytes()).then_some(*number))
            .unwrap_or_else(|| panic!("no stock charter named {charter}"));
        let setting = core_settings::Setting::Charter(number);
        let revision = kinds::revision(&self.world.store.rows);
        let Answer::Setting(shown) =
            self.world.party_read(Read::Setting { project: None, setting, revision, proposal: None })
        else {
            panic!("the charter {charter}'s setting is not shown")
        };
        let Some(core_settings::Value::Charter(mut value)) = shown.value else {
            panic!("the charter {charter} has no value")
        };
        value.documents = documents
            .iter()
            .map(|(repository, path, heading)| {
                let (owner, name) = repository.split_once('/').expect("a repository is owner/name");
                let segments = [b"forge".as_slice(), FORGE, owner.as_bytes(), name.as_bytes(), b"branch", b"main"];
                Document {
                    connector: 1,
                    name: authority::Name { segments: segments.map(Box::from).into() },
                    path: path.as_bytes().into(),
                    heading: heading.map(|heading| heading.as_bytes().into()),
                }
            })
            .collect();
        let item =
            core_settings::Item { setting, edit: core_settings::Edit::Set(core_settings::Value::Charter(value)) };
        let key = self.next_key();
        let owner = self.world.signed_in.expect("deployment owner signed in");
        self.world.send(kinds::change(owner, shown.revision, key, Box::new([item])));
        self.world.until(Until::Ready);
        assert_eq!(
            kinds::revision(&self.world.store.rows),
            shown.revision + 1,
            "the charter {charter}'s documents were kept: {:?}",
            self.world.web_replies
        );
        self.run_until_quiet();
    }

    /// The chat's run saves this document beside its copy, as its designer does, before it offers: the offers it
    /// makes hand the documents on to the work they start.
    pub fn chat_documents(&mut self, chat: u64, name: &str, text: &str) {
        self.plans.insert(chat, (name.to_owned(), text.to_owned()));
    }
}
