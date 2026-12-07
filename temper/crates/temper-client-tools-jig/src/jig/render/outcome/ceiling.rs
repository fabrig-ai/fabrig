//! Project funding names the ceiling and its remedy (jig/docs/design/domain/authority.md, 6).
use super::{Parts, ShellCall, Text, Value, c, next_step, project_fund, rows};
use skein_lib::bytes::concat;

pub(super) fn text(
    project: u32,
    holder: c::CeilingHolder,
    dimension: c::CeilingDimension,
    value: Option<u64>,
    application: &[u8],
    parts: &dyn Parts,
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
                settings_apply(parts, application, out);
            }
            c::CeilingHolder::Policy => {
                out.put(b"; fund the project first: ");
                out.put(&project_fund(parts, &concat(&[application, b" ctl "]), project, None));
            }
            c::CeilingHolder::Role(role) => {
                out.put(b"; lower the role first: ");
                out.put(&project_fund(parts, &concat(&[application, b" ctl "]), project, Some(role)));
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
            settings_apply(parts, application, out);
            out.put(b", or narrow the project's policy");
        }
        c::CeilingHolder::Policy | c::CeilingHolder::Role(_) => {
            out.put(b"; read the policy with ");
            let call = next_step::call(rows::SETTINGS_AT, &rows::SETTINGS, 0, &[]);
            out.put(&parts.print_call(&call, &concat(&[application, b" ctl "]), ShellCall::Text));
            out.put(b", and narrow the role or raise the project's policy");
        }
    }
}
fn settings_apply(parts: &dyn Parts, application: &[u8], out: &mut Text) {
    let help = next_step::call(
        rows::HELP_AT,
        &rows::HELP,
        0,
        &[(b"group", Value::Text(b"settings".as_slice().into())), (b"verb", Value::Text(b"apply".as_slice().into()))],
    );
    out.put(&parts.print_call(&help, application, ShellCall::Verbatim(b" ctl settings apply")));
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
