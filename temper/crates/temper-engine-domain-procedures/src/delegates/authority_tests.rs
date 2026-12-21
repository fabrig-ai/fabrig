//! A change's producer may message only when its change relays questions.
use super::{Budgets, DelegateConfig, change_delegate, forge, forge_change, tasks};
use alloc::boxed::Box;
use jig_domain_contract::settings::ToolFamilies;
use skein_lib::{Env, Queue, Time, Wall};
use temper_engine_step_kit::{change_row::change_row, goal_hold, start};

#[test]
fn a_producer_only_keeps_message_authority_on_a_question_route() {
    let mut limits = start::limits();
    limits.tasks.spec_bytes = 4096;
    limits.tasks.parameters = 3;
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    let connect = forge::Config { push: None, namespace: b"root".as_slice().into(), writers: Box::new([]) };
    let mut domain = forge::Domain::new(&env.limits.forge, 7, connect, &[], &[], false).expect("forge fixture");
    domain.restore_begin(env.wall);
    let config = DelegateConfig {
        budgets: Budgets::Off,
        finish_kind: None,
        land_kind: None,
        merge_kind: None,
        close_kind: None,
        head_kind: None,
        write_kind: None,
        tool_families: ToolFamilies::JIG,
        forge_connector: 0,
    };
    let mut row = change_row(None);
    let mut context = goal_hold::holder(Box::new([]));
    context.task = row.task;
    context.executor = tasks::Executor::Procedure { connector: config.forge_connector, code: super::CHANGE_CODE };
    context.spec.words = b"Make the change".as_slice().into();
    let message = config.tool_families.message;
    context.authority.tools = tasks::Tools(message.0);
    domain.keep_procedure_context(Box::new(context));

    for (route, keeps_message) in [(forge_change::Route::None, false), (forge_change::Route::Up, true)] {
        row.questions.route = route;
        let event = forge::Event::Restore { record: forge::Stored::Change(Box::new(row.clone())) };
        forge::step(&mut domain, &env.with(env.limits.forge), event, &mut Queue::uncapped());
        let producer = change_delegate(&domain, config, None, &env, row.task, forge_change::Delegate::Produce, None)
            .expect("the producer is drafted");
        assert_eq!(producer.authority.tools.0 & message.0 != 0, keeps_message, "route {route:?}");
    }
}
