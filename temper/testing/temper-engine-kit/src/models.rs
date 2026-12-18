//! A chat started on a model, and the picker switch of the deployment's catalogue: the choice a person makes in
//! the model picker, the switch an owner turns, and what a task's next run is told of its model.
use crate::D;
use crate::palette::HOME;
use jig_domain_contract::ops::{Act as Acting, Actor, Op};
use jig_domain_contract::requests::ApplicationScope;
use jig_domain_core::documents::Document;
use jig_domain_core::reads::{Answer, Read};
use jig_domain_core::settings as core_settings;
use jig_domain_people as people;
use skein_lib::{ReplyTo, Token};
use temper_engine_domain as engine;
use temper_engine_domain_world::forge_routes::Until;
use temper_engine_domain_world::{kinds, starting};

/// The highest catalogue number a story looks for: the numbers are sparse, and the kit's deployment holds few.
const CATALOGUE: u32 = 64;

impl D {
    /// A person starts a chat on the model named `model`, as the picker's choice does: the chat's task.
    pub fn chat_on(&mut self, model: &str, words: &str) -> u64 {
        let key = self.next_key();
        let llm = engine::WorkLlm { model: Some(model.as_bytes().into()), effort: None, speed: None, account: None };
        let call = engine::StartChat {
            project: HOME,
            words: words.as_bytes().into(),
            budget: None,
            deadline: None,
            llm: Some(llm),
            after: Box::new([]),
        };
        let started = starting::begin_chat(&mut self.world, key, call);
        let (task, ..) = starting::started(started, b"chat");
        self.files.insert(task, Vec::new());
        self.projects.insert(task, HOME);
        task
    }

    /// The name of the main model the task's document says its next run takes.
    pub fn next_run_model(&mut self, task: u64) -> Box<[u8]> {
        let Answer::Document(document) = self.world.party_read(Read::Task { task }) else {
            panic!("task {task} has no document")
        };
        let Document::Task(page) = *document else { panic!("task {task}'s read is not a task page") };
        let llm = page.llm.as_ref().expect("the document shows the next run's model");
        // The document counts models from nought; the catalogue's numbers start at one.
        let number = u32::from(llm.first.main.model) + 1;
        let (_, entry) = self
            .catalogue()
            .into_iter()
            .find(|(at, _)| *at == number)
            .unwrap_or_else(|| panic!("the document's model {number} is no catalogue model"));
        entry.model.name.clone()
    }

    /// Whether the catalogue model named `model` is on the picker, as the deployment keeps it.
    pub fn on_picker(&mut self, model: &str) -> bool {
        self.catalogue()
            .into_iter()
            .find_map(|(_, entry)| (entry.model.name.as_ref() == model.as_bytes()).then_some(entry.picker))
            .unwrap_or_else(|| panic!("no catalogue model named {model}"))
    }

    /// The owner turns the picker switch of the catalogue model named `model`, as the Models page does.
    pub fn set_picker(&mut self, model: &str, on: bool) {
        let number = self
            .catalogue()
            .into_iter()
            .find_map(|(number, entry)| (entry.model.name.as_ref() == model.as_bytes()).then_some(number))
            .unwrap_or_else(|| panic!("no catalogue model named {model}"));
        self.model_act(core_settings::catalogue::ModelAct::Picker { number, on });
    }

    /// The owner adds a model by name to the first model's provider, as the Models page does: it is on the picker.
    pub fn add_model(&mut self, name: &str) {
        let provider = self.catalogue().first().expect("a catalogue model").1.model.provider;
        self.model_act(core_settings::catalogue::ModelAct::Add { provider, name: name.as_bytes().into() });
    }

    fn model_act(&mut self, act: core_settings::catalogue::ModelAct) {
        let key = self.next_key();
        let before = kinds::revision(&self.world.store.rows);
        self.world.send(engine::Event::Party(engine::PartyInput::Act {
            act: Box::new(Acting::one(
                Actor::Party {
                    reply: ReplyTo::new(Token::new(u64::from(key))),
                    sign_in: self.world.signed_in.expect("deployment owner signed in"),
                    key: [key; 16],
                },
                ApplicationScope::Deployment,
                Op::ChangeSettings { against: 0, digest: [key; 32], projects: Box::new([]) },
            )),
            carrying: Some(jig_domain_core::Carrying::Model(act)),
            models: Box::new([]),
            kinds: Box::new([]),
        }));
        self.world.until(Until::Ready);
        assert_eq!(
            self.world.web_replies.last(),
            Some(&people::Reply::Outcome(people::Outcome::SettingsChanged { revision: before + 1 })),
            "the model act was kept"
        );
    }

    /// The deployment's catalogue models, by number.
    fn catalogue(&mut self) -> Vec<(u32, core_settings::CatalogueModel)> {
        let mut models = Vec::new();
        for number in 1..=CATALOGUE {
            let revision = kinds::revision(&self.world.store.rows);
            let answer = self.world.party_read(Read::Setting {
                project: None,
                setting: core_settings::Setting::Model(number),
                revision,
                proposal: None,
            });
            let Answer::Setting(shown) = answer else { continue };
            let Some(core_settings::Value::Model(entry)) = shown.value else { continue };
            models.push((number, *entry));
        }
        models
    }
}
