//! A party's LLM choice through the client: `me` names the models it may choose, a Create names
//! one, and the task's document shows it (client/domain/contract/requests.md, 2, and client/domain/contract/documents.md, 1).

use super::{CREATE, ME, PROJECT_NUMBER, PROOF_WAIT, Story, fixtures};
use jig_client::{Answered, Ask, Asker, Handle, Latest, Outcome, Watchable, contract};
use skein_lib::List;

const CHOSEN: Handle = Handle { asker: Asker::JIG, number: 6 };

fn text(bytes: &[u8]) -> contract::Text {
    contract::Text::new(bytes.into(), 32).expect("a short name")
}
fn named(model: &[u8], effort: &[u8], speed: &[u8]) -> contract::ModelEffort {
    contract::ModelEffort { model: text(model), effort: Some(text(effort)), speed: Some(text(speed)) }
}
/// A model's name, efforts, configured prices and optional description.
type Named = (Vec<u8>, Vec<Vec<u8>>, contract::ModelPrices, Option<Vec<u8>>);

/// Each model `me` names in the project, with its efforts.
fn me_models(story: &Story) -> Option<Vec<Named>> {
    let Some(Latest::Jig(contract::Delivery::Me(me))) = &story.client.document(ME)?.latest else { return None };
    let project = me.projects.iter().find(|row| row.project == PROJECT_NUMBER)?;
    Some(
        project
            .models
            .iter()
            .map(|model| {
                (
                    model.name.bytes().to_vec(),
                    model.efforts.iter().map(|value| value.bytes().to_vec()).collect(),
                    model.prices,
                    model.description.as_ref().map(|value| value.bytes().to_vec()),
                )
            })
            .collect(),
    )
}
/// The chosen task's delivered document.
fn chosen(story: &Story) -> Option<&contract::Task> {
    let Some(Latest::Jig(contract::Delivery::Task(task))) = &story.client.document(CHOSEN)?.latest else {
        return None;
    };
    Some(task)
}

#[test]
fn me_names_the_models_a_create_chooses_from_and_the_task_shows_the_choice() {
    let mut story = Story::live_batch_with(fixtures::SEED, true, |config, limits| {
        // The charter keeps the configured speeds with its model.
        limits.engine.run_bytes = 1024;
        config.core.defaults.charters[0].policy.resume = false;
        config.core.settings.models[0].speeds = [b"fast".as_slice(), b"ultrafast"]
            .map(|name| jig_domain_core::Speed {
                name: name.into(),
                also: Box::new([]),
                input_price: 2,
                cached_price: 2,
                cache_write_price: None,
                output_price: 2,
            })
            .into();
    });
    story.watch(ME, Watchable::Jig(contract::Subject::Me));
    assert!(story.run_until(|s| me_models(s).is_some(), PROOF_WAIT));
    assert_eq!(
        me_models(&story),
        Some(vec![(
            b"scripted".to_vec(),
            vec![b"low".to_vec(), b"high".to_vec()],
            contract::ModelPrices { input: 1, cached: 1, cache_write: None, output: 1, unit: 1_000_000 },
            Some(b"For scripted work".to_vec()),
        )])
    );
    let mut subagents = List::with_capacity(1);
    subagents.push(named(b"scripted", b"low", b"fast")).expect("one sub-agent");
    let choice = contract::LlmChoice {
        later: Some(contract::LlmLater {
            main: Some(named(b"scripted", b"low", b"standard")),
            subagents: Some(List::with_capacity(0)),
        }),
        account: None,
        main: Some(named(b"scripted", b"high", b"ultrafast")),
        subagents: Some(subagents),
    };
    let mut tasks = fixtures::create_tasks();
    tasks.get_mut(0).expect("first root").llm = Some(choice.clone());
    story.send(CREATE, Ask::Jig(Box::new(contract::Ask::Create { project: PROJECT_NUMBER, tasks })));
    assert!(story.run_until(|s| !s.answered(CREATE).is_empty(), PROOF_WAIT));
    let answered = story.answered(CREATE);
    let [
        Outcome::Answered(Answered::Jig(contract::Answer::Done(contract::Outcome::Document(
            contract::DocumentOutcome::Created { first: task, .. },
        )))),
    ] = answered.as_slice()
    else {
        panic!("created: {answered:?}");
    };
    let task = *task;
    story.watch(CHOSEN, Watchable::Jig(contract::Subject::Task { task }));
    assert!(story.run_until(|s| chosen(s).is_some(), PROOF_WAIT));
    assert_eq!(chosen(&story).map(|task| task.llm.clone()), Some(Some(choice)));
}

#[test]
fn a_client_role_model_edit_changes_the_models_in_me() {
    use jig_client::{Key, Readable, Readout};
    let mut story = Story::live_batch(fixtures::SEED, true);
    story.watch(ME, Watchable::Jig(contract::Subject::Me));
    assert!(story.run_until(|s| me_models(s).is_some_and(|rows| rows.len() == 1), PROOF_WAIT));
    let project = jig_client::Handle { asker: Asker::JIG, number: 29 };
    story.read(project, Readable::Jig(contract::Read::Project { project: PROJECT_NUMBER }));
    assert!(story.run_until(|s| !s.pages(project).is_empty(), PROOF_WAIT));
    let pages = story.pages(project);
    let [Readout::Jig(contract::ReadResult::Value(contract::ReadValue::Project(page)))] = pages.as_slice() else {
        panic!("project page")
    };
    let role = page.policy.roles.get(0).expect("owner role");
    let mut authority = role.authority.whole().expect("whole role authority");
    authority.models = Some(contract::AuthorityModels::Named(List::with_capacity(0)));
    let key = Key { asker: Asker::JIG, number: 601 };
    story.send(
        key,
        Ask::Jig(Box::new(contract::Ask::ChangePolicy {
            project: PROJECT_NUMBER,
            edit: contract::PolicyEdit::Role(contract::PolicyEditRole {
                number: role.number,
                authority,
                period_spend: role.period_spend,
                requests: role.requests,
                decides: role.decides,
            }),
        })),
    );
    assert!(story.run_until(|s| !s.answered(key).is_empty() && me_models(s) == Some(vec![]), PROOF_WAIT));
    assert!(matches!(
        story.answered(key).as_slice(),
        [Outcome::Answered(Answered::Jig(contract::Answer::Done(contract::Outcome::Document(
            contract::DocumentOutcome::PolicyChanged { .. }
        ))))]
    ));
}
