//! First-run pages (temper/docs/design/client/pages/README.md).
use crate::cards::CardWords as _;
use crate::{
    bindings::Bindings,
    look,
    words::{Word, Words},
};
use alloc::boxed::Box;
use skein_ui::{Builder, Role, Run, State, phrases::Hole};
use temper_client_domain::{
    Address, Domain, Step,
    forge::{connect, deployment},
    pages::Act,
};

fn text(b: &mut Builder, w: &Words, role: Role, word: Word) {
    b.open(role);
    if word == Word::WelcomeTitle {
        b.style(look::WELCOME_INTRO);
    }
    b.name(&w.say(word, &[]));
    w.text(b, word, &[]);
    b.close();
}
fn paragraph(b: &mut Builder, w: &Words, word: Word, style: skein_ui::Style) {
    b.open(Role::Paragraph);
    b.style(style);
    b.name(&w.say(word, &[]));
    w.text(b, word, &[]);
    b.close();
}
fn lead(b: &mut Builder, w: &Words) {
    paragraph(b, w, Word::WelcomeLead, look::WELCOME_TAGLINE);
    let describe = w.say(Word::WelcomeDescribe, &[]);
    let what = w.say(Word::WelcomeWhat, &[]);
    let want_and = w.say(Word::WelcomeWantAnd, &[]);
    let how = w.say(Word::WelcomeHow, &[]);
    let want_done = w.say(Word::WelcomeWantDone, &[]);
    b.open(Role::Paragraph);
    b.style(look::WELCOME_LEAD);
    b.name(&crate::accounts::words::join(&[&describe, &what, &want_and, &how, &want_done]));
    b.open(Role::Text);
    b.run(Run::Plain, &describe);
    b.run(Run::Strong, &what);
    b.run(Run::Plain, &want_and);
    b.run(Run::Strong, &how);
    b.run(Run::Plain, &want_done);
    b.close();
    b.close();
}
fn control(b: &mut Builder, w: &Words, bindings: &mut Bindings, word: Word, act: Act) {
    let name = w.say(word, &[]);
    let binding = bindings.insert(act.clone());
    if let Act::Go { .. } = act {
        crate::bindings::link(b, &name, binding);
        b.text(Run::Plain, &name);
    } else {
        b.open(Role::Button);
        b.name(&name);
        b.bind(binding);
    }
    if word == Word::WelcomeSetup || word == Word::WelcomeGoOn {
        b.style(look::FLOW_PRIMARY);
    } else if word == Word::WelcomePlayground || word == Word::PlaygroundTryAgain {
        b.style(look::FLOW_SECONDARY);
    } else if word != Word::WelcomePlaygroundInstead {
        b.style(look::FLOW_QUIET);
    }
    b.close();
}
fn go(b: &mut Builder, w: &Words, bindings: &mut Bindings, word: Word, step: Step) {
    control(b, w, bindings, word, Act::Go { address: Address::Welcome { step } });
}
/// The welcome's steps, in its frame's top bar (3.5).
pub fn steps(b: &mut Builder, root: &Domain, w: &Words, bindings: &mut Bindings, current: Step) {
    use temper_client_domain::pages::welcome;
    let model = welcome::model_too_large(root).is_none() && welcome::model_counts(root) == Some(true);
    let marks = welcome::step_marks(current, welcome::forge_kept(root), model);
    let [welcome, forge, model, ready] = marks;
    b.open(Role::List);
    b.name(&w.say(Word::WelcomeSteps, &[]));
    b.style(look::FLOW_STEPS);
    for (word, step, mark) in [
        (Word::WelcomeStep, Step::WelcomeAsked, welcome),
        (Word::WelcomeForgeStep, Step::Forge { forge: None }, forge),
        (Word::WelcomeModelStep, Step::Model { way: None }, model),
        (Word::WelcomeReadyStep, Step::Ready, ready),
    ] {
        b.open(Role::Item);
        b.style(look::FLOW_STEP);
        if mark.current {
            b.state(State::Current);
        }
        if mark.ticked {
            b.style(look::FLOW_DONE);
        }
        let name = w.say(word, &[]);
        crate::bindings::link(b, &name, bindings.insert(Act::Go { address: Address::Welcome { step } }));
        if mark.ticked && w.shell == crate::words::Shell::Terminal {
            b.text(Run::Plain, "✓ ".as_bytes());
        }
        b.text(Run::Plain, &name);
        b.close();
        b.close();
    }
    b.close();
}
fn card(b: &mut Builder, w: &Words, title: Word) {
    b.open(Role::Region);
    b.style(look::WELCOME_CARD);
    b.name(&w.say(title, &[]));
    text(b, w, Role::Heading { level: 2 }, title);
}
fn playground_control(b: &mut Builder, root: &Domain, w: &Words, bindings: &mut Bindings, busy: bool) {
    if busy {
        b.open(Role::Button);
        b.name(&w.say(Word::WelcomeStartingPlayground, &[]));
        b.style(look::FLOW_SECONDARY);
        b.style(look::WELCOME_STARTING);
        b.state(State::Disabled);
        b.state(State::Busy);
        b.close();
    } else if let Some(failure) = root.forge().playground_failure()
        && let Some(playground) = root.forge().playground()
    {
        let message = playground_failure(w, failure, Some((&playground.owner, &playground.name)));
        b.open(Role::Alert);
        b.name(&message);
        b.text(Run::Plain, &message);
        b.close();
        control(b, w, bindings, Word::PlaygroundTryAgain, Act::RetryPlayground);
    } else {
        control(b, w, bindings, Word::WelcomePlayground, Act::Playground);
    }
}

/// A playground start's why, also used in a held browser restart.
#[must_use]
pub fn playground_failure(
    w: &Words,
    failure: &temper_client_domain::forge::playground::StartFailure,
    repository: Option<(&[u8], &[u8])>,
) -> Box<[u8]> {
    use temper_client_domain::forge::{playground::StartFailure, words::lossy};
    match failure {
        StartFailure::Group(why) => w.say(Word::PlaygroundGroupFailed, &[Hole::Name(lossy(why))]),
        StartFailure::Account => w.say(Word::PlaygroundAccountFailed, &[]),
        StartFailure::Adoption => {
            if let Some((owner, name)) = repository {
                w.say(Word::PlaygroundAdoptionFailed, &[Hole::Name(owner.into()), Hole::Name(name.into())])
            } else {
                w.say(Word::PlaygroundAdoptionUnknown, &[])
            }
        }
        StartFailure::NotConnected => w.say(Word::PlaygroundNotConnected, &[]),
    }
}

fn setup_description(b: &mut Builder, w: &Words) {
    b.open(Role::Slot);
    b.style(look::WELCOME_SETUP_DESCRIPTION);
    b.open(Role::Paragraph);
    w.text(b, Word::WelcomeSetupDescription, &[]);
    b.close();
    b.close();
}

#[expect(clippy::too_many_arguments, reason = "welcome composes the forge and accounts flows with their bindings")]
pub fn main(
    b: &mut Builder,
    root: &Domain,
    w: &Words,
    bindings: &mut Bindings,
    accounts: &mut crate::accounts::Bindings,
    forge: &mut crate::forge::bindings::Bindings,
    step: Step,
    text_per_node: u32,
    sign_in: &crate::forge_sign_in::Forges,
) {
    b.open(Role::Main);
    b.style(look::MAIN);
    b.style(look::WELCOME);
    let Some(deployment::Answer { welcome: true, .. }) = root.forge().deployment() else {
        b.close();
        return;
    };
    let refused = temper_client_domain::pages::welcome::model_too_large(root);
    let playground = temper_client_domain::pages::welcome::playground_offered(root) == Some(true);
    match step {
        Step::Welcome | Step::WelcomeAsked => {
            let busy = root.playground_start_busy();
            let playground = playground || busy;
            text(b, w, Role::Heading { level: 1 }, Word::WelcomeTitle);
            if let Some(refused) = refused {
                model_refused(b, w, Word::WelcomeModelStep, refused);
            }
            if let Some(page) = root.pages().welcome()
                && (page.decided || busy)
            {
                lead(b, w);
                b.open(Role::Slot);
                b.style(look::WELCOME_CHOICES);
                card(b, w, Word::WelcomeSetup);
                setup_description(b, w);
                paragraph(b, w, Word::WelcomeSetupTime, look::WELCOME_MUTED);
                if busy {
                    b.open(Role::Link);
                    b.name(&w.say(Word::WelcomeSetup, &[]));
                    b.style(look::FLOW_PRIMARY);
                    b.style(look::WELCOME_HELD);
                    b.state(State::Disabled);
                    w.text(b, Word::WelcomeSetup, &[]);
                    b.close();
                } else if temper_client_domain::pages::welcome::forge_kept(root) {
                    go(b, w, bindings, Word::WelcomeGoOn, temper_client_domain::pages::welcome::go_on(root));
                } else {
                    go(b, w, bindings, Word::WelcomeSetup, Step::Forge { forge: None });
                }
                b.close();
                if playground {
                    card(b, w, Word::WelcomePlayground);
                    text(b, w, Role::Paragraph, Word::WelcomePlaygroundDescription);
                    paragraph(b, w, Word::WelcomePlaygroundCost, look::WELCOME_MUTED);
                    playground_control(b, root, w, bindings, busy);
                    b.close();
                }
                b.close();
                if playground {
                    paragraph(b, w, Word::WelcomeAfter, look::WELCOME_AFTER);
                }
                crate::column::box_line(b, w);
            }
        }
        Step::Forge { forge: forge_choice } => {
            text(b, w, Role::Heading { level: 1 }, Word::WelcomeForgeTitle);
            let playground = connect::playground(root.forge());
            let unfinished =
                forge_choice.is_none() && connect::unfinished(connect::records(root.forges()), playground).is_some();
            let kept = match crate::forge::connect::personal(root) {
                Some(row) => !unfinished && connect::status_shown(row, playground),
                None => false,
            };
            paragraph(b, w, if kept { Word::WelcomeForgeLeadKept } else { Word::WelcomeForgeLead }, look::WELCOME_LEAD);
            crate::forge::connect::welcome(b, root, w, bindings, forge, forge_choice, sign_in);
            if let Some(refused) = refused {
                model_refused(b, w, Word::WelcomeModelStep, refused);
            }
        }
        Step::Model { .. } => {
            if let Some(refused) = refused {
                text(b, w, Role::Heading { level: 1 }, Word::WelcomeModelTitle);
                model_refused(b, w, Word::WelcomeModelTitle, refused);
            } else {
                super::welcome_model::step(b, root, w, accounts, text_per_node);
            }
            pane(b, root, w, bindings, accounts, sign_in, text_per_node, PaneStep::Model);
        }
        Step::Ready => {
            ready(b, root, w, bindings, accounts, forge, sign_in, text_per_node);
        }
    }
    if let Step::Forge { .. } | Step::Model { .. } | Step::Ready = step {
        b.open(Role::Slot);
        b.style(look::WELCOME_FOOT);
        let back = match step {
            Step::Model { way: Some(_) } | Step::Ready => Step::Model { way: None },
            Step::Forge { forge: Some(_) } | Step::Model { way: None } => Step::Forge { forge: None },
            Step::Welcome | Step::WelcomeAsked | Step::Forge { forge: None } => Step::Welcome,
        };
        go(b, w, bindings, Word::WelcomeBack, back);
        if playground {
            control(b, w, bindings, Word::WelcomePlaygroundInstead, Act::Playground);
        }
        b.close();
    }
    b.close();
}

#[derive(Clone, Copy)]
enum PaneStep {
    Model,
    Ready,
}

/// A line with nothing yet keeps its label and, off its own step, its inline connect link.
fn none_yet(
    b: &mut Builder,
    w: &Words,
    bindings: &mut Bindings,
    label: Word,
    none: Word,
    link: Word,
    step: Option<Step>,
) {
    let name = crate::accounts::words::join(&[&w.say(label, &[]), b" ", &w.say(none, &[])]);
    b.open(Role::Slot);
    b.style(look::ACCOUNT_LINE);
    b.name(&name);
    b.open(Role::Text);
    b.run(Run::Strong, &w.say(label, &[]));
    b.run(Run::Plain, b" ");
    b.run(Run::Plain, &w.say(none, &[]));
    if step.is_some() {
        b.run(Run::Plain, " · ".as_bytes());
    }
    b.close();
    if let Some(step) = step {
        go(b, w, bindings, link, step);
    }
    b.close();
}
fn model_refused(b: &mut Builder, w: &Words, word: Word, refused: jig_client::TooLarge) {
    crate::common::too_large::part(b, w, &w.say(word, &[]), refused);
}

fn model_line(
    b: &mut Builder,
    root: &Domain,
    w: &Words,
    bindings: &mut Bindings,
    accounts: &mut crate::accounts::Bindings,
    text_per_node: u32,
    step: PaneStep,
) {
    let ready = match step {
        PaneStep::Model => false,
        PaneStep::Ready => true,
    };
    let trials_refused = root.forge().trials_too_large(root.client());
    if let Some(refused) = temper_client_domain::pages::welcome::model_too_large(root) {
        if ready {
            text(b, w, Role::Heading { level: 2 }, Word::WelcomeModelStep);
            model_refused(b, w, Word::WelcomeModelStep, refused);
        }
    } else if trials_refused.is_some() {
        if let Some(trial) = super::model_check::program_trial(root, w) {
            super::model_check::line(b, root, w, accounts, &trial, super::model_check::Place::Welcome);
        }
    } else if let Some(trial) = super::model_check::trial(root, w, &mut bindings.model_times) {
        super::model_check::line(b, root, w, accounts, &trial, super::model_check::Place::Welcome);
    } else if temper_client_domain::pages::welcome::model_usable(root).is_some() {
        if let Some(provider) = super::accounts::own_signing_name(root, w) {
            let detail = w.say(Word::WelcomeModelSigningIn, &[Hole::Name(provider)]);
            let name = crate::accounts::words::join(&[&w.say(Word::WelcomeModelStep, &[]), b" ", &detail]);
            b.open(Role::Paragraph);
            b.name(&name);
            b.open(Role::Text);
            b.run(Run::Strong, &w.say(Word::WelcomeModelStep, &[]));
            b.run(Run::Plain, b" ");
            b.run(Run::Plain, &detail);
            b.close();
            b.close();
        } else {
            none_yet(
                b,
                w,
                bindings,
                Word::WelcomeModelStep,
                Word::WelcomeNoModel,
                Word::WelcomeModelTitle,
                match step {
                    PaneStep::Model => None,
                    PaneStep::Ready => Some(Step::Model { way: None }),
                },
            );
            if ready {
                b.open(Role::Slot);
                b.style(look::WELCOME_END);
                super::connect_model::welcome_end(b, root, w, accounts);
                b.close();
            }
        }
    }
    if let Some(refused) = trials_refused {
        model_refused(b, w, Word::WelcomeModelStep, refused);
    }
    if ready
        && let Some(page) = root.pages().connect_model()
        && let Some(pending) = &page.request.pending
        && let Some(jig_client::Outcome::Answered(jig_client::Answered::Jig(jig_client::contract::Answer::Refused {
            ..
        }))) = &pending.outcome
    {
        super::accounts::outcome(b, root, w, accounts, &page.request, text_per_node);
    }
}
#[expect(
    clippy::too_many_arguments,
    reason = "Ready composes the form, pane and three binding sets with the text bound"
)]
fn ready(
    b: &mut Builder,
    root: &Domain,
    w: &Words,
    bindings: &mut Bindings,
    accounts: &mut crate::accounts::Bindings,
    forge: &mut crate::forge::bindings::Bindings,
    sign_in: &crate::forge_sign_in::Forges,
    text_per_node: u32,
) {
    use crate::forge::connect;
    let refused = temper_client_domain::pages::welcome::model_too_large(root).is_some();
    let done = !refused && temper_client_domain::pages::welcome::ready(root);
    if done || root.pages().default_project().busy() {
        text(b, w, Role::Heading { level: 1 }, Word::WelcomeReadyStep);
        ready_lead(b, root, w);
    } else {
        text(b, w, Role::Heading { level: 1 }, Word::WelcomeReadyTitle);
        if !refused {
            paragraph(b, w, Word::WelcomeDefaultWait, look::WELCOME_LEAD);
        }
    }
    let row = connect::personal(root);
    if let Some(row) = row {
        connect::setup_ending(b, root, w, forge, row);
    }
    let reading = match row {
        Some(row) => root.pages().welcome_reading(row),
        None => None,
    };
    first_project(b, root, w, bindings, done, reading);
    if let Some(row) = row
        && temper_client_domain::forge::connect::underway(row)
        && !temper_client_domain::pages::welcome::forge_connected(row)
    {
        paragraph(b, w, Word::WelcomeForgeStillSettingUp, look::FLOW_FACTS);
    }
    pane(b, root, w, bindings, accounts, sign_in, text_per_node, PaneStep::Ready);
}
#[expect(clippy::too_many_arguments, reason = "both welcome steps share the pane and its rendering context")]
fn pane(
    b: &mut Builder,
    root: &Domain,
    w: &Words,
    bindings: &mut Bindings,
    accounts: &mut crate::accounts::Bindings,
    sign_in: &crate::forge_sign_in::Forges,
    text_per_node: u32,
    step: PaneStep,
) {
    use crate::forge::connect;
    b.open(Role::Complementary);
    b.style(look::WELCOME_STATUS);
    b.name(&w.say(Word::WelcomeForgeAndModel, &[]));
    if let Some(row) = connect::personal(root) {
        connect::welcome_line(b, root, w, row);
        crate::forge::forges::open_link(b, w, row, sign_in, Some(look::FLOW_QUIET));
    } else {
        none_yet(
            b,
            w,
            bindings,
            Word::WelcomeForgeStep,
            Word::WelcomeNoForge,
            Word::WelcomeForgeTitle,
            Some(Step::Forge { forge: None }),
        );
    }
    model_line(b, root, w, bindings, accounts, text_per_node, step);
    b.close();
}
fn ready_lead(b: &mut Builder, root: &Domain, w: &Words) {
    let (word, hole) = if let Some(first) = root.pages().welcome_first() {
        let name = temper_client_domain::forge::words::full_name(&first.owner, &first.name);
        (Word::WelcomeReadyRepositoryLead, Some(Hole::Name(name)))
    } else if let Some(copies) = root.pages().welcome_copies() {
        if copies.addresses.len() > 1 {
            (
                Word::WelcomeReadyCopiesLead,
                Some(Hole::Number(u64::try_from(copies.addresses.len()).expect("copy count fits"))),
            )
        } else if let Some(address) = copies.addresses.first()
            && let Some((org, name)) = temper_client_domain::forge::making::target(address)
        {
            (
                Word::WelcomeReadyRepositoryLead,
                Some(Hole::Name(temper_client_domain::forge::words::full_name(&org, &name))),
            )
        } else {
            (Word::WelcomeReadyLead, None)
        }
    } else {
        (Word::WelcomeReadyLead, None)
    };
    let mut holes = skein_lib::List::with_capacity(1);
    if let Some(hole) = hole {
        holes.push(hole).expect("one lead hole");
    }
    b.open(Role::Paragraph);
    b.style(look::WELCOME_LEAD);
    b.name(&w.say(word, holes.as_slice()));
    w.text(b, word, holes.as_slice());
    b.close();
}
/// Ready's form: the offered or written name, then Create, which makes
/// the project and opens it (3.5).
fn first_project(
    b: &mut Builder,
    root: &Domain,
    w: &Words,
    bindings: &mut Bindings,
    done: bool,
    reading: Option<&[u8]>,
) {
    use crate::flow::{self, Control};
    let state = root.pages().default_project();
    let offered = root.pages().welcome_offered();
    let label = w.say(Word::WelcomeDefaultProject, &[]);
    b.open(Role::Form);
    b.style(look::WELCOME_PROJECT);
    b.name(&label);
    b.open(Role::TextField);
    b.name(&label);
    b.value(state.shown(&offered), temper_client_domain::pages::shown(root.pages()));
    if state.busy() || reading.is_some() {
        b.state(State::Disabled);
    } else if done {
        b.state(State::SubmitsOnEnter);
    }
    if state.unnamed && reading.is_none() {
        b.state(State::Invalid);
    }
    b.bind(bindings.insert(Act::DefaultName { words: Box::default() }));
    b.close();
    if let Some(first) = state.adopting() {
        let target = temper_client_domain::forge::words::full_name(&first.owner, &first.name);
        let adopting = w.say(Word::WelcomeAdoptingFirst, &[Hole::Name(target)]);
        flow::control(b, Control::PrimaryDisabled { name: &adopting });
    } else if state.busy() {
        let making = w.say(Word::WelcomeMakingDefault, &[Hole::Name(state.asked(&offered).into())]);
        flow::control(b, Control::PrimaryDisabled { name: &making });
    } else if let Some(account) = reading {
        let reading = w.say(Word::WelcomeReadingGitHub, &[Hole::Name(account.into())]);
        flow::control(b, Control::PrimaryDisabled { name: &reading });
    } else {
        let create = w.say(Word::WelcomeCreateProject, &[]);
        flow::control(
            b,
            if done {
                Control::PrimaryButton { name: &create, to: bindings.insert(Act::MakeDefault) }
            } else {
                Control::PrimaryDisabled { name: &create }
            },
        );
    }
    if state.unnamed && reading.is_none() {
        let holes = &[Hole::Name(offered)];
        b.open(Role::Alert);
        b.name(&w.say(Word::WelcomeDefaultUnnamed, holes));
        w.text(b, Word::WelcomeDefaultUnnamed, holes);
        b.close();
    }
    match &state.ended {
        Some(temper_client_domain::pages::welcome::Ended::Refused(refusal)) => {
            b.open(Role::Alert);
            w.text(b, Word::WelcomeDefaultRefused, &[]);
            w.refusal(b, refusal, w.name_bytes);
            b.close();
        }
        Some(temper_client_domain::pages::welcome::Ended::Unknown) => {
            text(b, w, Role::Alert, Word::WelcomeDefaultUnknown);
        }
        None => {}
    }
    paragraph(b, w, Word::WelcomeRenameLater, look::WELCOME_AFTER);
    b.close();
}
