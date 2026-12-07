//! Project funding names the ceiling and its remedy (jig/docs/design/domain/authority.md, 6).
use super::{Parts, Text, c};
use crate::jig::{
    argv,
    call::{Call, Project, Value, Values},
    render::ShellCall,
    rows,
    table::Tool,
};
use alloc::boxed::Box;
use skein_lib::bytes::concat;

pub(super) fn text(
    project: u32,
    holder: c::CeilingHolder,
    dimension: c::CeilingDimension,
    value: Option<u64>,
    application: &[u8],
    parts: Option<&dyn Parts>,
    out: &mut Text,
) {
    out.put(b"project fund: ");
    if dimension == c::CeilingDimension::PeriodSpend {
        match holder {
            c::CeilingHolder::Rules => out.put(b"past the rules' period spend"),
            c::CeilingHolder::Policy => out.put(b"past the project's period spend"),
            c::CeilingHolder::Role(role) => {
                out.put(b"below role ");
                out.number(u64::from(role));
                out.put(b"'s period spend");
            }
        }
        scalar(value, dimension, out);
        match holder {
            c::CeilingHolder::Rules => {
                out.put(b"; raise the rules first with ");
                out.put(application);
                out.put(b" ctl settings apply");
            }
            c::CeilingHolder::Policy => {
                out.put(b"; fund the project first: ");
                fund(project, None, application, parts, out);
            }
            c::CeilingHolder::Role(role) => {
                out.put(b"; lower the role first: ");
                fund(project, Some(role), application, parts, out);
            }
        }
        return;
    }
    match holder {
        c::CeilingHolder::Rules => out.put(b"the project's authority is past the rules' "),
        c::CeilingHolder::Policy => out.put(b"a role's authority is past the project's "),
        c::CeilingHolder::Role(role) => {
            out.put(b"the project's authority is below role ");
            out.number(u64::from(role));
            out.put(b"'s ");
        }
    }
    out.put(match dimension {
        c::CeilingDimension::PeriodSpend => b"period spend",
        c::CeilingDimension::Spend => b"spend",
        c::CeilingDimension::Tools => b"tools",
        c::CeilingDimension::Tasks => b"delegation's tasks",
        c::CeilingDimension::Depth => b"depth",
        c::CeilingDimension::Executors => b"executors",
        c::CeilingDimension::Grants => b"grants",
        c::CeilingDimension::Deadline => b"deadline",
        c::CeilingDimension::Notes => b"notes",
    });
    scalar(value, dimension, out);
    match holder {
        c::CeilingHolder::Rules => {
            out.put(b"; raise the rules with ");
            out.put(application);
            out.put(b" ctl settings apply, or narrow the project's policy");
        }
        c::CeilingHolder::Policy | c::CeilingHolder::Role(_) => {
            out.put(b"; read the policy with ");
            let call = Call { tool: rows::SETTINGS_AT, form: 0, values: Box::default(), key: None };
            print(call, &rows::SETTINGS, application, parts, out);
            out.put(b", and narrow the role or raise the project's policy");
        }
    }
}
fn fund(project: u32, role: Option<u32>, application: &[u8], parts: Option<&dyn Parts>, out: &mut Text) {
    let role = match role {
        Some(role) => Some(Values::One(Value::Number(u64::from(role)))),
        None => None,
    };
    let call = Call {
        tool: rows::PROJECT_FUND_AT,
        form: 0,
        values: Box::new([
            Some(Values::One(Value::Project(Project::Number(project)))),
            Some(Values::One(Value::Placeholder(b"AMOUNT"))),
            role,
        ]),
        key: None,
    };
    print(call, &rows::PROJECT_FUND, application, parts, out);
}

fn print(mut call: Call, row: &Tool, application: &[u8], parts: Option<&dyn Parts>, out: &mut Text) {
    let prefix = concat(&[application, b" ctl "]);
    if let Some(parts) = parts {
        out.put(&parts.print_call(&call, &prefix, ShellCall::Text));
    } else {
        // Callers of the standalone outcome renderer have no host parts and use shell spelling.
        call.tool = 0;
        out.put(&argv::shell_call(&[row], &call, &prefix, ShellCall::Text));
    }
}

fn scalar(value: Option<u64>, dimension: c::CeilingDimension, out: &mut Text) {
    if let Some(value) = value {
        out.put(b", ");
        if dimension == c::CeilingDimension::Spend || dimension == c::CeilingDimension::PeriodSpend {
            super::super::amount(value, out);
        } else {
            out.number(value);
        }
    }
}
