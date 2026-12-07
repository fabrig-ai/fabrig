//! Bind displayed calls to a host's tool table (client/ctl/tools.md, 1).
use super::{Parts, ShellCall};
use crate::jig::{
    call::{Call, Project, Value, Values},
    table::{Argument, Kind, Tool},
};
use alloc::boxed::Box;
use skein_lib::List;

/// Bind a displayed follow-up's named arguments to its row's first form.
#[derive(Debug)]
pub struct Suggestion {
    form: &'static [Argument],
    call: Call,
}

#[must_use]
pub fn find_tool(tools: &[&Tool], name: &[u8]) -> Option<u8> {
    for (index, row) in tools.iter().enumerate() {
        if row.name == name {
            return Some(u8::try_from(index).expect("tool index fits"));
        }
    }
    None
}

impl Suggestion {
    #[must_use]
    pub fn new(tools: &[&Tool], name: &[u8]) -> Self {
        let tool = find_tool(tools, name).expect("every suggested tool has a row");
        let form = tools.get(usize::from(tool)).expect("tool index").forms.first().expect("tool form");
        let mut values = List::with_capacity(u32::try_from(form.len()).expect("argument count fits"));
        for _ in *form {
            values.push(None).expect("one slot per argument");
        }
        Self { form, call: Call { tool, form: 0, values: values.into_boxed(), key: None } }
    }

    pub fn set(&mut self, name: &[u8], values: Values) {
        for (spec, slot) in self.form.iter().zip(&mut self.call.values) {
            if spec.name == name {
                *slot = Some(values);
                return;
            }
        }
        unreachable!("every suggested argument belongs to the form")
    }

    pub fn arg(&mut self, name: &[u8], value: Value) {
        self.set(name, Values::One(value));
    }

    pub fn number(&mut self, name: &[u8], number: u64) {
        self.arg(name, Value::Number(number));
    }

    pub fn project(&mut self, project: u32) {
        self.arg(b"project", Value::Project(Project::Number(project)));
    }

    pub fn text(&mut self, name: &[u8], word: &[u8]) {
        self.arg(name, Value::Text(word.into()));
    }

    pub fn word(&mut self, name: &[u8], word: &[u8]) {
        for spec in self.form {
            if spec.name == name
                && let Kind::Word { set } = spec.kind
            {
                for (index, option) in set.iter().enumerate() {
                    if *option == word {
                        self.arg(name, Value::Word(u8::try_from(index).expect("word index fits")));
                        return;
                    }
                }
            }
        }
        unreachable!("every suggested choice belongs to the form's word set")
    }

    pub fn placeholder(&mut self, name: &[u8], word: &'static [u8]) {
        self.arg(name, Value::Placeholder(word));
    }

    #[must_use]
    pub fn print(&self, parts: &dyn Parts, prefix: &[u8], shell: ShellCall<'_>) -> Box<[u8]> {
        parts.print_call(&self.call, prefix, shell)
    }
}
