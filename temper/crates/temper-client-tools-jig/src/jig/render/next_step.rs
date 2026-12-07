//! Typed next steps shared by the task, inbox and act results (temper/docs/design/client/ctl/mcp.md, 6).
use super::{Parts, ShellCall};
use crate::jig::{
    call::{Call, Value, Values},
    rows,
    subject::Condition,
    table::Tool,
};
use alloc::boxed::Box;
use skein_lib::{Decimal, List};

pub(super) fn call(tool: u8, row: &Tool, form: u8, arguments: &[(&[u8], Value)]) -> Call {
    let specs = row.forms.get(usize::from(form)).expect("printed form");
    let mut values = List::with_capacity(u32::try_from(specs.len()).expect("argument count fits"));
    for _ in *specs {
        values.push(None).expect("one slot per argument");
    }
    let mut call = Call { tool, form, values: values.into_boxed(), key: None };
    for (name, value) in arguments {
        set(&mut call, row, name, value.clone());
    }
    call
}

pub(super) fn print(parts: &dyn Parts, tool: u8, row: &Tool, arguments: &[(&[u8], Value)]) -> Box<[u8]> {
    parts.print_call(&call(tool, row, 0, arguments), b"", ShellCall::Text)
}

pub(super) fn task_show(parts: &dyn Parts, task: u64) -> Box<[u8]> {
    print(parts, rows::TASK_AT, &rows::TASK, &[(b"task", Value::Number(task))])
}

pub(super) fn task_activity(parts: &dyn Parts, prefix: &[u8], task: u64) -> Box<[u8]> {
    let call = call(rows::ACTIVITY_AT, &rows::ACTIVITY, 0, &[(b"task", Value::Number(task))]);
    parts.print_call(&call, prefix, ShellCall::Text)
}

pub(super) fn account_list(parts: &dyn Parts, settled: bool) -> Box<[u8]> {
    let until = [(b"until".as_slice(), Value::Condition(Condition::Settled))];
    print(parts, rows::ACCOUNTS_AT, &rows::ACCOUNTS, if settled { &until } else { &[] })
}

pub(super) fn account_verify(parts: &dyn Parts, account: Option<u32>) -> Box<[u8]> {
    let account = match account {
        Some(n) => Value::Number(u64::from(n)),
        None => Value::Placeholder(b"ACCOUNT"),
    };
    print(parts, rows::VERIFY_AT, &rows::VERIFY, &[(b"account", account), (b"source", Value::Word(2))])
}

/// A revisioned person answer puts its flags before the positional words in shell results.
pub(super) fn person_answer(parts: &dyn Parts, task: u64, revision: u64, form: u8, keyed: bool) -> Box<[u8]> {
    let (control, tail): (Option<(&[u8], Value)>, &[u8]) = match form {
        1 => (Some((b"choice", Value::Placeholder(b"CHOICE"))), b" CHOICE TEXT"),
        2 => (None, b" TEXT"),
        3 => (Some((b"approve", Value::Placeholder(b"STATE"))), b" --approve STATE [TEXT]"),
        _ => unreachable!("revisioned answer offer"),
    };
    let mut call = call(
        rows::ANSWER_AT,
        &rows::ANSWER,
        form,
        &[(b"task", Value::Number(task)), (b"rev", Value::Number(revision)), (b"text", Value::Placeholder(b"TEXT"))],
    );
    if let Some((argument, value)) = control {
        set(&mut call, &rows::ANSWER, argument, value);
    }
    let shell = skein_lib::bytes::concat(&[
        b"task answer ",
        Decimal::of(task).as_bytes(),
        b" --rev ",
        Decimal::of(revision).as_bytes(),
        tail,
        if keyed { b" --key KEY" } else { b"" },
    ]);
    parts.print_call(&call, b"", ShellCall::Verbatim(&shell))
}

pub(super) fn set(call: &mut Call, row: &Tool, name: &[u8], value: Value) {
    let specs = row.forms.get(usize::from(call.form)).expect("printed form");
    for (spec, slot) in specs.iter().zip(&mut call.values) {
        if spec.name == name {
            *slot = Some(Values::One(value));
            return;
        }
    }
    unreachable!("named argument belongs to the printed form");
}
