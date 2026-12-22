//! A copy chat plans its answer groups from the questions its work has asked.
use super::*;
use temper_engine_domain_world::observed_run::ObservedRun;

const TITLE: &[u8] = b"What may be decided for your person";
const PROJECT_WAYS: &[u8] = br"
offer = ['change', 'reviewed']
[defaults]
questions = 'up'
[[defaults.reaches.narrow]]
kind = 'implementation'
words = 'Project item, not a work item'
class = 'must-ask'
";

pub(super) fn brief(run: &ObservedRun) -> Option<String> {
    let charter = run.charter();
    assert!(charter.grants.host_tools.iter().any(|tool| tool.name.as_ref() == b"decided"));
    let section = charter.brief.sections.iter().find(|section| section.title.as_ref() == TITLE)?;
    Some(str::from_utf8(&section.text).expect("decided section text").lines().skip(1).collect::<Vec<_>>().join("\n"))
}

pub(super) fn method(words: &str, class: &str) -> Vec<u8> {
    [
        b"takes = ['words']\n".as_slice(),
        GIVE,
        format!("\n[[reaches.narrow]]\nkind = 'implementation'\nwords = '{words}'\nclass = '{class}'\n").as_bytes(),
    ]
    .concat()
}

fn start_work(world: &mut World, chat: &engine::Assignment, key: u8, way: &[u8], edit: &[u8]) -> (u64, ObservedRun) {
    let offer = copy(world, chat.task).next_offer;
    super::super::multiple::deliver_exit(world, chat, way, edit);
    let call = Application::AcceptOffer(accept_request(chat.task, offer));
    let change = work_task(&application(world, key, u64::from(key), call), None);
    (change, wait_producer(world, change))
}

fn under(world: &mut World, chat: &engine::Assignment, key: u64, question: u64) -> engine::CallAnswer {
    let engine::Tool::Decided(mut call) = decided::question_tool(question) else { panic!("decided tool") };
    call.under = 8;
    world.scripted_call(chat, key, engine::Tool::Decided(call))
}

#[test]
fn a_copy_chat_lists_the_open_work_questions_by_the_table_that_judges_them() {
    let first_way = method("Keep the existing wording", "decide");
    let second_way = method("Change the existing wording", "must-ask");
    let mut world = handover_world(PROJECT_WAYS, &first_way, 8, &[(b".temper/ways/reviewed.toml", &second_way)]);
    // Both producers can be running when the question wakes their chat.
    world.send(protocol::hello_with(CHANNEL, 0, 3, stock_bounds(), Box::new([])));
    let (task, _, _) = started(begin_chat(&mut world, 180, chat_request()), b"chat");
    let first = first_turn(&mut world, task);
    assert_eq!(brief(&first), None, "no questions and no listing of the chat's own classes");
    let (one, first_producer) = start_work(&mut world, &first, 181, HAND, b"First patch");
    let second = say(&mut world, task, 182);
    let (two, second_producer) = start_work(&mut world, &second, 183, b"reviewed", b"Second patch");

    world.producer_question(&first_producer, 1, b"Keep it as is?");
    let earlier = open_question(&mut world, task, one);
    let wake = next_chat(&mut world, task, second.attempt);
    let one_group = format!("For question {earlier}:\n- 8, implementation: Keep the existing wording; decided.");
    assert_eq!(brief(&wake).as_deref(), Some(one_group.as_str()));

    world.producer_question(&second_producer, 1, b"Change the wording?");
    let later = open_question(&mut world, task, two);
    assert!(earlier < later);
    assert_eq!(brief(&wake).as_deref(), Some(one_group.as_str()), "the running brief stays as planned");
    world.scripted_read_inbox(&wake);
    judgement::park_card_chat(&mut world, &wake);
    let mut row = live_task(&world, task).clone();
    let message = tasks::Tools(jig_domain_core::ToolFamilies::JIG.message.0);
    row.authority.tools = message;
    world.store.seed(Box::new([Record::Core(core::Record::Tasks(tasks::Stored::Live(Box::new(row))))]), Box::new([]));
    world.restart_same();
    world.sign_in();
    let next = say(&mut world, task, 184);
    assert_eq!(next.run.authority.tools, message, "the chat has message authority alone");
    let both = format!(
        "{one_group}\nFor question {later}:\n- 8, implementation: Change the existing wording; asks whatever the dial."
    );
    assert_eq!(brief(&next).as_deref(), Some(both.as_str()));

    let answer = under(&mut world, &next, 201, earlier);
    let engine::CallAnswer::Decided {
        took: Some(_),
        reach: Some(reach),
        feedback: Some(forge_top::DecidedFeedback::Answered { asker, question }),
    } = answer
    else {
        panic!("first table decides: {answer:?}")
    };
    assert_eq!((asker, question, reach.under, reach.class), (one, earlier, 8, Class::Decide));
    let answer = under(&mut world, &next, 202, later);
    let card = judgement::card_from(&answer, later);
    let engine::CallAnswer::Decided { reach: Some(reach), .. } = answer else { panic!("second table asks") };
    assert_eq!((reach.under, reach.class), (8, Class::MustAsk));
    world.scripted_read_inbox(&next);
    judgement::park_card_chat(&mut world, &next);
    judgement::answer_card(&mut world, card, people::PersonResult::Report { words: b"Yes".as_slice().into() });
    let after_card = next_chat(&mut world, task, next.attempt);
    assert_eq!(open_question(&mut world, task, two), later, "a carded question is still open");
    assert_eq!(brief(&after_card), None, "neither the answered question nor the judged question may be listed");
    world.close();
}
