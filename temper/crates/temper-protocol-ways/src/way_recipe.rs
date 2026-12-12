//! The recipe schema (temper/docs/design/protocol/way-file.md, 3–4).
use crate::way_doing::doing;
use crate::way_landing::{catch_up, freshness, into, landing, lens};
use crate::way_llm::{self, Later, Outer};
use crate::way_names::Place;
use crate::way_share::{self, Source};
use crate::way_toml::{File, line, member, name_words, repeated, unknown};
use crate::{AgentCharter, ComposedPart, ContractKind, Edge, Executor, Holding, Landing, Producer, Recipe, Wake};
use alloc::boxed::Box;
use jig_domain_contract::{
    ops::{REASON_NAMES, Reasons},
    recipes::is_name,
};
use skein_lib::{List, bytes};
use skein_toml::{Table, Value, ValueKind};

pub(crate) const TASKS: u32 = 8;
const EXITS: &[u8] = b"a chat's exits are the ways `offer` names that have `takes`";
const GATE_NAMES: &[u8] = b"an array of at most 8 distinct gate recipe names";

pub(crate) fn tasks(file: &mut File, value: Value, defaults: bool) -> Option<Box<[Recipe]>> {
    let why = if defaults { b"a table of at most 8 gate recipes".as_slice() } else { b"a table of 1 to 8 recipes" };
    let table = file.table(value, b"tasks", why)?;
    let count = file.entries(table).end;
    if count > TASKS || (!defaults && count == 0) {
        file.bad(value, b"tasks", why);
        return None;
    }
    let mut all = List::with_capacity(count);
    for index in file.entries(table) {
        let entry = file.entry(table, index);
        let name = bytes::copy_of(file.key(entry));
        if !is_name(&name) {
            file.faults.add(line(entry.line), name_words(&name));
            continue;
        }
        if let Some(recipe) = recipe(file, name, entry.value, defaults) {
            all.push(recipe).expect("a slot for every recipe");
        }
    }
    Some(all.into_boxed())
}

fn recipe(file: &mut File, name: Box<[u8]>, value: Value, defaults: bool) -> Option<Recipe> {
    let table = file.table(value, &name, b"a recipe table")?;
    // The holdings decide which branch members are available. Parse them once, before the walk.
    let default_name = if defaults { Some(name.as_ref()) } else { None };
    let executor = read_executor(file, table, line(value.line), default_name)?;
    let class = executor_name(&executor);
    let mut holding = None;
    if (class == b"agent" || class == b"gathering")
        && !defaults
        && let Some(raw) = file.value(table, b"holds")
    {
        holding = holds(file, raw, class == b"gathering");
    }
    let contract = read_contract(file, table, class);
    let mut row = recipe_row(name, executor, contract, holding);
    for index in file.entries(table) {
        let entry = file.entry(table, index);
        let key = bytes::copy_of(file.key(entry));
        let raw = entry.value;
        if key.as_ref() == b"offers" {
            file.bad(raw, &key, EXITS);
        } else if !recipe_key(&key) {
            file.faults.add(line(raw.line), unknown(&key));
        } else if key.as_ref() == b"executor" {
            // The discriminator was read before the other members.
        } else if key.as_ref() == b"contract" {
            if class == b"change" || class == b"gathering" {
                misplaced(file, raw, &key, b"only an agent or a person names a contract", &row.name, class);
            }
        } else if permitted(file, &row, &key, raw) {
            if defaults && !Place::DefaultGate.recognizes(&key) {
                file.bad(
                    raw,
                    &key,
                    b"a default gate recipe holds only `executor`, `contract`, `doing`, `lens`, `advisory` and `freshness`",
                );
            } else {
                member_value(file, table, &mut row, &key, raw);
            }
        }
    }
    if defaults {
        if class != b"agent" || contract != Some(ContractKind::Verdict) {
            let at = if class == b"agent" {
                file.at(table, b"contract").max(line(value.line))
            } else {
                file.at(table, b"executor").max(line(value.line))
            };
            file.faults.add(at, member(&row.name, b"a default gate must be an agent with `contract = \"verdict\"`"));
        }
    } else {
        match row.executor {
            Executor::Change => {
                let _producer = file.required(table, b"producer", line(value.line));
            }
            Executor::Gathering => {
                let _gathers = file.required(table, b"gathers", line(value.line));
            }
            Executor::Agent { .. } | Executor::Person => {}
        }
    }
    Some(row)
}

fn recipe_row(name: Box<[u8]>, executor: Executor, contract: Option<ContractKind>, holding: Option<Holding>) -> Recipe {
    Recipe {
        name,
        executor,
        contract,
        holds: holding,
        labels: None,
        conversation: None,
        delegates: None,
        wakes: None,
        budget: None,
        deadline: None,
        priority: None,
        tracked: None,
        doing: None,
        lens: None,
        advisory: None,
        freshness: None,
        max_verdicts: None,
        gathers: None,
        into: None,
        producer: None,
        gates: None,
        landing: Landing::EMPTY,
        share: None,
        catch_up: None,
    }
}

pub(crate) fn chat(file: &mut File, value: Value) -> Recipe {
    let mut row = recipe_row(b"chat".as_slice().into(), Executor::Person, None, None);
    let Some(table) = file.table(value, b"chat", b"a chat recipe table") else { return row };
    let at = line(value.line);
    if let Some(raw) = file.required(table, b"executor", at)
        && let Some(agent) = file.table(raw, b"executor", b"an agent table for the chat")
        && let Some(executor) = charter_executor(file, agent, line(raw.line), None)
    {
        row.executor = executor;
    }
    let _holds = file.required(table, b"holds", at);
    let _conversation = file.required(table, b"conversation", at);
    for index in file.entries(table) {
        let entry = file.entry(table, index);
        let key = bytes::copy_of(file.key(entry));
        let raw = entry.value;
        if !Place::Chat.recognizes(&key) {
            if let Some(why) = chat_refusal(&key) {
                file.bad(raw, &key, why);
            } else {
                file.faults.add(line(entry.line), unknown(&key));
            }
            continue;
        }
        match key.as_ref() {
            b"executor" => {}
            b"holds" => {
                let why = b"the chat must have `holds = [\"copy\"]`";
                if let Some(array) = file.bounded(raw, &key, why, 1, 1, false) {
                    let item = file.element(array, 0);
                    if file.string(item) == Some(b"copy") {
                        row.holds = Some(Holding::Copy);
                    } else {
                        file.bad(item, &key, why);
                    }
                }
            }
            b"conversation" => {
                if let ValueKind::Boolean(true) = raw.kind {
                    row.conversation = Some(true);
                } else {
                    file.bad(raw, &key, b"the chat must have `conversation = true`");
                }
            }
            b"contract" => {
                if file.string(raw) == Some(b"report") {
                    row.contract = Some(ContractKind::Report);
                } else {
                    file.bad(raw, &key, b"the chat's contract is `report`");
                }
            }
            _ => member_value(file, table, &mut row, &key, raw),
        }
    }
    row
}

fn chat_refusal(key: &[u8]) -> Option<&'static [u8]> {
    match key {
        b"delegates" => Some(b"the chat starts nothing; its exits are offers"),
        b"offers" => Some(EXITS),
        b"tracked" | b"priority" => Some(b"the chat is untracked"),
        _ if recipe_key(key) => Some(b"the chat's recipe has no such member"),
        _ => None,
    }
}

pub(crate) fn executor_name(executor: &Executor) -> &'static [u8] {
    match executor {
        Executor::Agent { .. } => b"agent",
        Executor::Person => b"person",
        Executor::Change => b"change",
        Executor::Gathering => b"gathering",
    }
}

fn recipe_key(key: &[u8]) -> bool {
    key == b"questions"
        || Place::Recipe.recognizes(key)
        || Place::Change.recognizes(key)
        || Place::Branch.recognizes(key)
}

fn permitted(file: &mut File, row: &Recipe, key: &[u8], raw: Value) -> bool {
    let class = executor_name(&row.executor);
    let agent = class == b"agent";
    let person = class == b"person";
    let change = class == b"change";
    let gathering = class == b"gathering";
    let branch = row.holds == Some(Holding::Branch);
    let why: &[u8] = match key {
        b"budget" | b"deadline" | b"priority" => return true,
        b"labels" if person && row.contract != Some(ContractKind::Report) => return true,
        b"labels" => b"only a person's verdict names labels",
        b"holds" if agent || gathering => return true,
        b"holds" => b"only an agent or a gathering holds",
        b"conversation" | b"delegates" | b"wakes" if agent => return true,
        b"conversation" | b"delegates" | b"wakes" => b"only an agent has this member",
        b"tracked" | b"doing" if agent || person => return true,
        b"tracked" => b"only an agent or a person can set tracking",
        b"doing" => b"only an agent or a person shows a word while it runs",
        b"lens" | b"advisory" | b"freshness" | b"max_verdicts"
            if agent && row.contract == Some(ContractKind::Verdict) =>
        {
            return true;
        }
        b"lens" | b"advisory" | b"freshness" | b"max_verdicts" => {
            b"only an agent with `contract = \"verdict\"` can set this member"
        }
        b"lands" | b"catch_up" if branch => return true,
        b"lands" => b"only a branch holder lands",
        b"catch_up" => b"only a branch holder sets how it catches up",
        b"into" | b"landing" | b"gates" | b"share" if change || branch => return true,
        b"into" | b"landing" | b"gates" | b"share" => b"only a change or a branch holder has this member",
        b"producer" | b"questions" if change => return true,
        b"producer" | b"questions" => b"only a change has this member",
        b"gathers" if gathering => return true,
        b"gathers" => b"only a gathering gathers",
        _ => unreachable!("the reader checks recipe keys before their placement"),
    };
    misplaced(file, raw, key, why, &row.name, class);
    false
}

fn misplaced(file: &mut File, raw: Value, key: &[u8], why: &[u8], name: &[u8], class: &[u8]) {
    let article = if class == b"agent" { b"an ".as_slice() } else { b"a " };
    file.faults.add(line(raw.line), bytes::concat(&[b"`", key, b"`: ", why, b"; `", name, b"` is ", article, class]));
}

fn member_value(file: &mut File, table: Table, row: &mut Recipe, key: &[u8], raw: Value) {
    match key {
        b"holds" => {} // Read before members whose availability depends on the holding.
        b"labels" => row.labels = file.names(raw, key, b"an array of 1 to 8 distinct verdict labels", 1, 8),
        b"conversation" => row.conversation = file.boolean(table, key),
        b"delegates" => row.delegates = delegates(file, raw),
        b"wakes" => row.wakes = wakes(file, raw),
        b"budget" => row.budget = budget(file, table, raw),
        b"deadline" => row.deadline = file.whole(raw, key, 60, 31_536_000, b"whole seconds from 60 to 31,536,000"),
        b"priority" => row.priority = priority(file, raw),
        b"tracked" => row.tracked = file.boolean(table, key),
        b"doing" => row.doing = doing(file, raw),
        b"lens" => row.lens = lens(file, raw),
        b"advisory" => row.advisory = file.boolean(table, key),
        b"freshness" => row.freshness = freshness(file, raw),
        b"max_verdicts" => row.max_verdicts = max_verdicts(file, raw),
        b"lands" => {
            if file.string(raw) != Some(b"whole") {
                file.bad(raw, key, b"`whole`");
            }
        }
        b"gathers" => row.gathers = file.name(raw, key, b"a recipe name"),
        b"into" => row.into = into(file, raw),
        b"producer" => {
            if file.string(raw) == Some(b"handed") {
                row.producer = Some(Producer::Handed);
            } else if let Some(name) = file.name(raw, key, b"a producer recipe name or `handed`") {
                row.producer = Some(Producer::Recipe(name));
            }
        }
        b"gates" => row.gates = gate_names(file, raw, key),
        b"landing" => row.landing = landing(file, raw, key).unwrap_or(Landing::EMPTY),
        b"questions" => file.retired_questions(raw, file.at(table, key)),
        b"share" => row.share = way_share::read_share(file, raw, Source::Recipe),
        b"catch_up" => row.catch_up = catch_up(file, raw),
        _ => unreachable!("only the recipe's permitted members are read"),
    }
}

pub(crate) fn gate_names(file: &mut File, raw: Value, key: &[u8]) -> Option<Box<[Box<[u8]>]>> {
    file.names(raw, key, GATE_NAMES, 0, TASKS)
}

pub(crate) fn priority(file: &mut File, raw: Value) -> Option<u32> {
    file.whole(raw, b"priority", 0, u32::MAX, b"a whole number from 0 to 4,294,967,295")
}

pub(crate) fn max_verdicts(file: &mut File, raw: Value) -> Option<u32> {
    file.whole(raw, b"max_verdicts", 1, u32::MAX, b"a whole number from 1 to 4,294,967,295")
}

fn read_executor(file: &mut File, table: Table, at: u32, default_name: Option<&[u8]>) -> Option<Executor> {
    let raw = file.required(table, b"executor", at)?;
    if let Some(name) = file.string(raw) {
        return match name {
            b"change" => Some(Executor::Change),
            b"gathering" => Some(Executor::Gathering),
            b"person" => Some(Executor::Person),
            _ => {
                bad_executor(file, raw);
                None
            }
        };
    }
    let agent = file.table(raw, b"executor", b"`change`, `gathering`, `person` or an agent table")?;
    charter_executor(file, agent, line(raw.line), default_name)
}

fn bad_executor(file: &mut File, value: Value) {
    file.bad(value, b"executor", b"`change`, `gathering`, `person` or an agent table");
}

fn charter_executor(file: &mut File, table: Table, at: u32, default_name: Option<&[u8]>) -> Option<Executor> {
    let later = if default_name.is_some() { Later::Procedure } else { Later::Allowed };
    let llm = way_llm::fields(file, table, Outer::Executor, later);
    let mut settings = None;
    if let Some(raw) = file.value(table, b"settings") {
        settings = file.name(raw, b"settings", b"a settings charter name");
    }
    let raw = file.required(table, b"agent", at)?;
    let charter = if let Some(name) = default_name {
        if crate::way_toml::as_table(raw).is_some() {
            let key = bytes::concat(&[b"tasks.", name, b".executor.agent"]);
            file.bad(raw, &key, b"a default's gate names a charter; compose in a way's file");
            return None;
        }
        AgentCharter::Named(file.name(raw, b"agent", b"a charter name")?)
    } else if file.string(raw).is_some() {
        AgentCharter::Named(file.name(raw, b"agent", b"a charter name")?)
    } else {
        composed(file, raw)?
    };
    Some(Executor::Agent { charter, settings, llm })
}

fn composed(file: &mut File, raw: Value) -> Option<AgentCharter> {
    let table = file.table(raw, b"agent", b"a charter name or a table of instructions and parts")?;
    file.keys(table, Place::Composition);
    let instructions = if let Some(value) = file.required(table, b"instructions", line(raw.line)) {
        // Reusing an instructions file means joining its text again, in order.
        instruction_names(file, value)
    } else {
        None
    };
    let mut parts = List::with_capacity(16);
    if let Some(value) = file.value(table, b"parts")
        && let Some(array) = file.bounded(value, b"parts", b"an array of at most 16 parts", 0, 16, true)
    {
        for index in file.elements(array) {
            let raw = file.element(array, index);
            if let Some(part) = composed_part(file, raw) {
                parts.push(part).expect("at most sixteen parts");
            }
        }
    }
    Some(AgentCharter::Composed { instructions: instructions?, parts: parts.into_boxed() })
}

fn instruction_names(file: &mut File, raw: Value) -> Option<Box<[Box<[u8]>]>> {
    let why = b"an array of 1 to 8 charter file names";
    let array = file.bounded(raw, b"instructions", why, 1, 8, false)?;
    let mut names = List::with_capacity(8);
    for index in file.elements(array) {
        let value = file.element(array, index);
        if let Some(name) = file.name(value, b"instructions", why) {
            names.push(name).expect("at most eight instruction files");
        }
    }
    Some(names.into_boxed())
}

fn composed_part(file: &mut File, raw: Value) -> Option<ComposedPart> {
    let table = file.table(raw, b"parts", b"a part table with on and file")?;
    file.keys(table, Place::Part);
    let at = line(raw.line);
    let on = file.required(table, b"on", at);
    let name = file.required(table, b"file", at);
    let on = if let Some(value) = on { reasons(file, value) } else { None };
    let name = if let Some(value) = name { file.name(value, b"file", b"a charter file name") } else { None };
    Some(ComposedPart { on: on?, file: name? })
}

fn reasons(file: &mut File, raw: Value) -> Option<Box<[Reasons]>> {
    let count = u32::try_from(REASON_NAMES.len()).expect("jig's reasons fit a list");
    let why = b"an array of distinct jig reason names, at least one";
    let array = file.bounded(raw, b"on", why, 1, count, false)?;
    let mut reasons = List::with_capacity(count);
    let mut seen = Reasons::EMPTY;
    for index in file.elements(array) {
        let value = file.element(array, index);
        let Some(name) = file.string(value) else {
            file.bad(value, b"on", why);
            continue;
        };
        if let Some(reason) = Reasons::named(name) {
            if seen.meets(reason) {
                let name = bytes::copy_of(name);
                repeated(&mut file.faults, line(value.line), b"on", &name);
            } else {
                seen = seen.union(reason);
                reasons.push(reason).expect("a slot for every reason");
            }
        } else {
            let why = bytes::concat(&[b"`on`: `", name, b"` is no reason a part is selected by"]);
            file.faults.add(line(value.line), why);
        }
    }
    Some(reasons.into_boxed())
}

fn read_contract(file: &mut File, table: Table, class: &[u8]) -> Option<ContractKind> {
    let raw = file.value(table, b"contract")?;
    if class != b"agent" && class != b"person" {
        // The member walk names the executor and its misplaced member.
        return None;
    }
    match file.string(raw) {
        Some(b"report") => Some(ContractKind::Report),
        Some(b"verdict") => Some(ContractKind::Verdict),
        Some(b"change") if class != b"person" => Some(ContractKind::Change),
        Some(_) | None => {
            let why = if class == b"person" {
                b"`report` or `verdict` for a person".as_slice()
            } else {
                b"`report`, `verdict` or `change`"
            };
            file.bad(raw, b"contract", why);
            None
        }
    }
}

fn holds(file: &mut File, raw: Value, gathering: bool) -> Option<Holding> {
    let why = if gathering { b"`[]` or `[\"branch\"]` for a gathering".as_slice() } else { b"`[]` or `[\"branch\"]`" };
    let array = file.bounded(raw, b"holds", why, 0, 1, false)?;
    if file.elements(array).is_empty() {
        return Some(Holding::None);
    }
    let value = file.element(array, 0);
    match file.string(value) {
        Some(b"branch") => Some(Holding::Branch),
        Some(b"copy") if !gathering => {
            file.bad(value, b"holds", b"a copy is the chat's alone, `[chat]` in ways.toml");
            None
        }
        Some(_) | None => {
            file.bad(value, b"holds", why);
            None
        }
    }
}

fn delegates(file: &mut File, raw: Value) -> Option<Box<[Edge]>> {
    let why = b"a table of at most 8 delegated recipes";
    let table = file.table(raw, b"delegates", why)?;
    if file.entries(table).end > TASKS {
        file.bad(raw, b"delegates", why);
        return None;
    }
    let mut edges = List::with_capacity(TASKS);
    for index in file.entries(table) {
        let entry = file.entry(table, index);
        let recipe = bytes::copy_of(file.key(entry));
        if !is_name(&recipe) {
            file.faults.add(line(entry.line), name_words(&recipe));
            continue;
        }
        let Some(edge) = file.table(entry.value, &recipe, b"a delegation table") else { continue };
        file.keys(edge, Place::Delegation);
        let mut at_most = None;
        if let Some(value) = file.value(edge, b"at_most") {
            at_most = file.whole(value, b"at_most", 0, u32::MAX, b"a whole number from 0 to 4,294,967,295");
        }
        edges.push(Edge { recipe, at_most }).expect("at most eight edges");
    }
    Some(edges.into_boxed())
}

fn wakes(file: &mut File, raw: Value) -> Option<Box<[Wake]>> {
    let why = b"an array of distinct wake names: results, questions, news, words or timers";
    let array = file.bounded(raw, b"wakes", why, 0, 5, false)?;
    let mut wakes = List::with_capacity(5);
    for index in file.elements(array) {
        let value = file.element(array, index);
        let wake = match file.string(value) {
            Some(b"results") => Wake::Results,
            Some(b"questions") => Wake::Questions,
            Some(b"news") => Wake::News,
            Some(b"words") => Wake::Words,
            Some(b"timers") => Wake::Timers,
            Some(_) | None => {
                file.bad(value, b"wakes", why);
                continue;
            }
        };
        if wakes.as_slice().contains(&wake) {
            let name = bytes::copy_of(file.string(value).expect("wake names are strings"));
            repeated(&mut file.faults, line(value.line), b"wakes", &name);
        } else {
            wakes.push(wake).expect("at most five wakes");
        }
    }
    Some(wakes.into_boxed())
}

fn budget(file: &mut File, table: Table, raw: Value) -> Option<u64> {
    let found = match raw.kind {
        ValueKind::Integer(number) if file.doc.integer_radix(table, b"budget") == Some(10) => {
            if let Ok(amount) = u64::try_from(number) { amount.checked_mul(100) } else { None }
        }
        ValueKind::Float(text) => crate::read_amount(file.doc.text(text).expect("the amount belongs to the document")),
        ValueKind::Integer(_)
        | ValueKind::String(_)
        | ValueKind::Table(_)
        | ValueKind::Array(_)
        | ValueKind::ArrayOfTables(_)
        | ValueKind::DateTime { .. }
        | ValueKind::Boolean(_) => None,
    };
    if found.is_none() {
        file.bad(raw, b"budget", b"an amount with at most two decimals, as 130 or 1.25");
    }
    found
}
