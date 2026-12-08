//! The deployment's forge tools (temper/docs/design/client/ctl/areas.md).
use crate::jig::render::suggestion::Suggestion;
use crate::jig::table::{
    Keyed, Kind,
    Occurs::{Optional, Required},
    Reach, Tool, flag, positional, switch,
};
pub const READ: Tool = Tool {
    name: b"forge list",
    line: b"Read the deployment's forges",
    prints:
        b"A line per forge, `forge N`, its resource host, kind, mode and connection, its App, installations and repositories being made, then `digest: forges`",
    result: b"forges",
    forms: &[&[
        flag(b"since", b"DIGEST", Kind::Digest, Optional, b"Wait until it differs from the read that printed DIGEST"),
        flag(
            b"until",
            b"CONDITION",
            Kind::NamedNumber {
                words: &[b"settled", b"changed"],
                prefixes: &[b"connected:", b"made:"],
                min: 1,
                max: 65535,
            },
            Optional,
            b"Wait until it holds: settled, connected:FORGE, made:FORGE, or changed",
        ),
        flag(
            b"timeout",
            b"DURATION",
            Kind::Duration,
            Optional,
            b"How long a wait lasts; 300 seconds when absent, at most 3600",
        ),
    ]],
    keyed: Keyed::Never,
    reach: Reach::Read,
    area: 6,
    notes: b"An installation not yet accepted prints the `forge accept FORGE\nINSTALLATION` that accepts it.\n",
};
pub const SET_UP: Tool = Tool {
    name: b"forge setup",
    line: b"Set up the owned Forgejo on this machine, with a first repository",
    prints: b"`setting up`, then, once Forgejo runs, the adoption of its first repository",
    result: b"forge-setup",
    forms: &[&[
        positional(b"forge", b"FORGE", Kind::NumberRange { min: 1, max: 65535 }, Optional, b"A kept owned Forgejo; a new one when absent"),
        flag(b"org", b"ORG", Kind::Literal, Optional, b"The organization; work when absent"),
        flag(b"repository", b"REPOSITORY", Kind::Literal, Optional, b"The first repository; hello when absent"),
        flag(
            b"project",
            b"PROJECT",
            Kind::Project { empty: true },
            Optional,
            b"Adopt into this project; a new project named after the repository when absent",
        ),
        switch(b"playground", b"Make the playground's repository, playground/widget, instead; no --org or --repository"),
    ]],
    keyed: Keyed::Optional,
    reach: Reach::Shell { lock: true },
    area: 6,
    notes: b"It waits up to 300 seconds while the box fetches, prepares and\nstarts Forgejo and its runner, then adopts the repository as the\nproject's home, landing on main, with CI. Past the wait, it prints\nthe forges and `not met: timeout` (exit 3): wait with forge list\n--until made:FORGE, then read it. `refused: not under the box` (exit\n2): the deployment is no box; start temper with `temper box` to set\none up. Not offered: only one owned forge is offered; use forge list, project make NAME --key KEY, then repository make --project PROJECT --forge FORGE ORG/NAME --until adopted --key KEY.\n",
};
pub const CONNECT: Tool = Tool {
    name: b"forge connect",
    line: b"Connect GitHub through an App, or a Forgejo by its tokens or as its site admin",
    prints: b"`connecting`, then the wait to make; for github, the address to open in a browser",
    result: b"forge-connect",
    forms: &[
        &[
            positional(b"forge", b"FORGE", Kind::NumberRange { min: 1, max: 65535 }, Required, b"GitHub's forge number"),
            positional(
                b"way",
                b"github-app",
                Kind::Word { set: &[b"github-app"] },
                Required,
                b"An App of your own, or one another owns",
            ),
            positional(b"id", b"APP", Kind::NumberRange { min: 1, max: u64::MAX }, Required, b"The App's id"),
            positional(b"file", b"FILE", Kind::File, Required, b"The private file of the App's PEM key"),
            switch(b"read-only", b"Leave the App's webhook as it is"),
        ],
        &[
            positional(b"forge", b"FORGE", Kind::NumberRange { min: 1, max: 65535 }, Required, b"GitHub's forge number"),
            positional(
                b"way",
                b"github",
                Kind::Word { set: &[b"github"] },
                Required,
                b"temper's App, made in a browser from its manifest",
            ),
        ],
        &[
            positional(b"forge", b"FORGE", Kind::NumberRange { min: 1, max: 65535 }, Required, b"The Forgejo's forge number"),
            positional(b"way", b"forgejo", Kind::Word { set: &[b"forgejo"] }, Required, b"As a Forgejo user, by their tokens"),
            positional(b"file", b"FILE", Kind::File, Required, b"The private tokens file of the Forgejo user"),
        ],
        &[
            positional(b"forge", b"FORGE", Kind::NumberRange { min: 1, max: 65535 }, Required, b"The Forgejo's forge number"),
            positional(
                b"way",
                b"forgejo-admin",
                Kind::Word { set: &[b"forgejo-admin"] },
                Required,
                b"As the Forgejo's site admin",
            ),
            positional(b"file", b"FILE", Kind::File, Required, b"The private file of the admin's token"),
            flag(b"first", b"ORG/REPOSITORY", Kind::Literal, Optional, b"Make this first repository, ORG/NAME"),
            flag(
                b"project",
                b"PROJECT",
                Kind::Project { empty: false },
                Optional,
                b"Adopt it into this project; a new one named after it when absent",
            ),
            flag(b"label", b"LABEL", Kind::Literal, Optional, b"The runner's label; docker when absent"),
        ],
        &[
            positional(
                b"way",
                b"github-app",
                Kind::Word { set: &[b"github-app"] },
                Required,
                b"An App of your own, or one another owns",
            ),
            positional(b"id", b"APP", Kind::NumberRange { min: 1, max: u64::MAX }, Required, b"The App's id"),
            positional(b"file", b"FILE", Kind::File, Required, b"The private file of the App's PEM key"),
            switch(b"read-only", b"Leave the App's webhook as it is"),
        ],
        &[
            positional(
                b"way",
                b"github",
                Kind::Word { set: &[b"github"] },
                Required,
                b"temper's App, made in a browser from its manifest",
            ),
        ],
        &[
            positional(
                b"way",
                b"forgejo-admin",
                Kind::Word { set: &[b"forgejo-admin"] },
                Required,
                b"As the Forgejo's site admin",
            ),
            positional(b"file", b"FILE", Kind::File, Required, b"The private file of the admin's token"),
            flag(b"first", b"ORG/REPOSITORY", Kind::Literal, Optional, b"Make this first repository, ORG/NAME"),
            flag(
                b"project",
                b"PROJECT",
                Kind::Project { empty: false },
                Optional,
                b"Adopt it into this project; a new one named after it when absent",
            ),
            flag(b"label", b"LABEL", Kind::Literal, Optional, b"The runner's label; docker when absent"),
            flag(b"api", b"HOST:PORT", Kind::Literal, Required, b"The Forgejo API host and port"),
            flag(b"tls", b"NAME", Kind::Literal, Optional, b"The TLS server name; plaintext when absent"),
            flag(b"git", b"URL", Kind::Literal, Required, b"The git address"),
            flag(b"web", b"URL", Kind::Literal, Optional, b"The web address"),
            flag(b"git-program", b"FILE", Kind::Literal, Optional, b"The git executable; the worker's git when absent"),
        ],
        &[
            positional(b"way", b"forgejo", Kind::Word { set: &[b"forgejo"] }, Required, b"As a Forgejo user, by their tokens"),
            positional(b"file", b"FILE", Kind::File, Required, b"The private tokens file of the Forgejo user"),
            flag(b"api", b"HOST:PORT", Kind::Literal, Required, b"The Forgejo API host and port"),
            flag(b"tls", b"NAME", Kind::Literal, Optional, b"The TLS server name; plaintext when absent"),
            flag(b"git", b"URL", Kind::Literal, Required, b"The git address"),
            flag(b"web", b"URL", Kind::Literal, Optional, b"The web address"),
            flag(b"git-program", b"FILE", Kind::Literal, Optional, b"The git executable; the worker's git when absent"),
        ],
    ],
    keyed: Keyed::Required,
    reach: Reach::Shell { lock: true },
    area: 6,
    notes: b"The key or tokens file holds 1 to 4085 bytes after one final\nnewline is trimmed. Then forge list --until connected:FORGE, or,\nafter a browser, --until settled.\nA tokens file has one `NAME VALUE` line per item: api, git and\nwebhook_secret, each at most once, one space then a nonempty value\nto the line's end; no other line. Connect needs api and git.\nWith `--first`, it goes on to make and adopt that repository, and\nprints its project. `connected already` (exit 2): the forge holds a\nkey or tokens; forge replace replaces them.\n",
};
pub const REPLACE: Tool = Tool {
    name: b"forge replace",
    line: b"Replace a forge's App key, or a Forgejo's tokens",
    prints: b"`connecting`, then `forge list --until connected:FORGE`",
    result: b"forge-replace",
    forms: &[&[
        positional(b"forge", b"FORGE", Kind::NumberRange { min: 1, max: 65535 }, Required, b"The connected or stopped forge's number"),
        positional(b"file", b"FILE", Kind::File, Required, b"The private file of the App's new PEM key, or the Forgejo user's tokens"),
    ]],
    keyed: Keyed::Required,
    reach: Reach::Shell { lock: true },
    area: 6,
    notes: b"On GitHub, the new key must be of the same App. On a connected\nForgejo, the tokens must answer as the same user: api, git or both,\nand webhook_secret when its hooks' secret changes. Each new value\nreplaces the old, then the forge connects with them. A tokens file\nhas one `NAME VALUE` line per item: api, git and webhook_secret,\neach at most once, one space then a nonempty value to the line's\nend; no other line. A value is never printed. `not connected`\n(exit 2): connect it first. `busy` (exit 2): it is connecting.\n",
};
pub const INSTALL: Tool = Tool {
    name: b"forge install",
    line: b"Print a fresh link that installs GitHub's App on another account",
    prints: b"`Open this address in a browser on the engine's machine:`, the address, then `forge list --until settled`",
    result: b"forge-install",
    forms: &[&[positional(b"forge", b"FORGE", Kind::NumberRange { min: 1, max: 65535 }, Required, b"GitHub's forge number")]],
    keyed: Keyed::Optional,
    reach: Reach::Shell { lock: true },
    area: 6,
    notes: b"An installation made through this link is accepted. One made on\nGitHub without it is accepted with forge accept.\n",
};
pub const LINK_CLIENT: Tool = Tool {
    name: b"forge link-client",
    line: b"Keep or clear a Forgejo's public OAuth2 client ID",
    prints: b"`link client kept on forge F; its redirect address: ADDRESS`, or `cleared`",
    result: b"forge-link-client",
    forms: &[&[
        positional(b"forge", b"FORGE", Kind::NumberRange { min: 1, max: 65535 }, Required, b"The Forgejo's forge number"),
        positional(b"client", b"CLIENT", Kind::Literal, Optional, b"The public OAuth2 application's client ID; omit to clear it"),
    ]],
    keyed: Keyed::Never,
    reach: Reach::Shell { lock: true },
    area: 6,
    notes: b"A deployment owner sets this on a kept Forgejo. Register the\nredirect with Forgejo as PUBLIC/forges/FORGE/link, substituting\ntemper's public address for PUBLIC, or its listener address if\nno public address is configured. Leave Confidential client off.\n",
};
pub const LINK: Tool = Tool {
    name: b"forge link",
    line: b"Link your own Forgejo account",
    prints: b"An address to open without CODE; `linked: LOGIN (user U) on HOST` with CODE",
    result: b"forge-link",
    forms: &[&[
        positional(b"forge", b"FORGE", Kind::NumberRange { min: 1, max: 65535 }, Required, b"The Forgejo's forge number"),
        positional(b"code", b"CODE", Kind::Literal, Optional, b"The finishing code shown in the browser"),
    ]],
    keyed: Keyed::Never,
    reach: Reach::Shell { lock: true },
    area: 6,
    notes: b"Open the address in a browser signed in to Forgejo as yourself.\nThen run forge link FORGE CODE from the same temper sign-in.\nThe owner sets the client ID with forge link-client first.\n",
};
pub const ACCEPT: Tool = Tool {
    name: b"forge accept",
    line: b"Accept a GitHub App installation made already",
    prints: b"`accepted: installation N on forge N`, then the forge repositories call to make",
    result: b"forge-accept",
    forms: &[&[
        positional(b"forge", b"FORGE", Kind::NumberRange { min: 1, max: 65535 }, Required, b"GitHub's forge number"),
        positional(
            b"installation",
            b"INSTALLATION",
            Kind::NumberRange { min: 1, max: u64::MAX },
            Required,
            b"The installation's id, as forges prints it",
        ),
    ]],
    keyed: Keyed::Optional,
    reach: Reach::Act,
    area: 6,
    notes: b"It needs no browser, and an installation accepted already answers\nthe same. `GitHub has no installation I of this App` (exit 2): read\nforge list for the ids.\n",
};
pub const REPOSITORIES: Tool = Tool {
    name: b"forge repositories",
    line: b"Read a page of the repositories a forge reaches",
    prints: b"A line per repository, `OWNER/NAME`, whether private, its id and its owner's id, then the next page's call or `No more repositories follow.`",
    result: b"repositories",
    forms: &[&[
        positional(b"forge", b"FORGE", Kind::NumberRange { min: 1, max: 65535 }, Required, b"The forge's number"),
        flag(
            b"installation",
            b"INSTALLATION",
            Kind::NumberRange { min: 1, max: u64::MAX },
            Optional,
            b"Only this accepted installation, by its id",
        ),
        flag(b"page", b"PAGE", Kind::NumberRange { min: 1, max: 4_294_967_295 }, Optional, b"The page, from 1; 1 when absent"),
    ]],
    keyed: Keyed::Never,
    reach: Reach::Shell { lock: false },
    area: 6,
    notes: b"On GitHub, name the installation whose repositories you want: forge\nlist prints its id.\n",
};
mod connection;
mod link_account;
mod repositories;
pub(crate) mod tokens;
pub const DEMO_START: Tool = Tool {
    name: b"playground start",
    line: b"Start the playground; run it again to finish what is not done",
    prints: b"`running`",
    result: b"playground-start",
    forms: &[&[]],
    keyed: Keyed::Optional,
    reach: Reach::Act,
    area: 6,
    notes: b"It returns once the playground runs. A failed start names its step,\nthe fakes, the account, the adoption or the forge, and the same\ncall again finishes it. `refused: not offered` (exit 2): this\ndeployment has no playground.\n",
};

pub const REMOVE: Tool = Tool {
    name: b"forge remove",
    line: b"Remove a forge from the deployment",
    prints: b"`removed`, or `refused: WHY` (exit 2)",
    result: b"forge-remove",
    forms: &[&[positional(
        b"forge",
        b"FORGE",
        Kind::NumberRange { min: 1, max: 65535 },
        Required,
        b"The forge's number",
    )]],
    keyed: Keyed::Optional,
    reach: Reach::Act,
    area: 6,
    notes: b"",
};
pub const PLAYGROUND_END: Tool = Tool {
    name: b"playground end",
    line: b"End the playground and set up temper",
    prints: b"`reset`, or `refused: not offered` (exit 2)",
    result: b"playground-end",
    forms: &[&[]],
    keyed: Keyed::Optional,
    reach: Reach::Act,
    area: 6,
    notes: b"",
};
mod lifecycle;

use crate::{
    Context, Limits, demo,
    jig::{
        self,
        call::{Value, number, value},
        digest::Digest,
        render::{self, Parts, ShellCall, Text},
        runner::{Called, Out},
    },
};
use alloc::{boxed::Box, collections::BTreeMap};
use jig_client::{Client, Event, Handle, Key, Latest, Outcome, State, Told, Why};
use skein_json::writer::Encoder;
use skein_lib::{Env, Queue, Time};
use temper_client_domain_forge::{
    forge::{
        forges::{
            self as domain, Connection, First, FirstState, Offer, Row, SetUpAnswer, SetUpOutcome, SetUpRefusal, Step,
        },
        playground::StartAnswer,
        words,
    },
    owner::Owner,
};

#[derive(Debug)]
pub struct Forges {
    waiting: BTreeMap<u32, Called>,
    pending: BTreeMap<Key, SettingUp>,
    playground_reads: demo::Reads,
    watches: BTreeMap<Handle, Watching>,
    adopting: BTreeMap<Key, Adopting>,
    starting: BTreeMap<Key, Starting>,
    json: bool,
    connections: BTreeMap<Key, connection::Pending>,
    links: BTreeMap<Key, link_account::Pending>,
    pages: BTreeMap<Key, repositories::Pending>,
    lifecycle: BTreeMap<Key, lifecycle::Pending>,
}
#[derive(Debug)]
struct Intent {
    playground: bool,
    forge: u16,
    org: Box<[u8]>,
    repository: Box<[u8]>,
    project: jig::call::Project,
}
#[derive(Debug)]
struct SettingUp {
    intent: Option<Intent>,
    called: Option<Called>,
}
#[derive(Debug)]
struct Adopting {
    project_name: Box<[u8]>,
    called: Called,
    adoption: temper_client_domain_forge::forge::Adoption,
}
#[derive(Debug)]
struct Starting {
    called: Called,
    value: temper_client_domain_forge::forge::start::StartIn,
}
#[derive(Debug)]
struct Watching {
    called: Called,
    setup: Option<Intent>,
    since: Option<Digest>,
    first: Option<Digest>,
    deadline: Option<Time>,
}
impl Forges {
    #[expect(clippy::new_without_default, reason = "the tools root constructs its child explicitly")]
    #[must_use]
    pub fn new() -> Self {
        Self {
            waiting: BTreeMap::new(),
            pending: BTreeMap::new(),
            playground_reads: demo::Reads::new(),
            watches: BTreeMap::new(),
            adopting: BTreeMap::new(),
            starting: BTreeMap::new(),
            json: false,
            connections: BTreeMap::new(),
            links: BTreeMap::new(),
            pages: BTreeMap::new(),
            lifecycle: BTreeMap::new(),
        }
    }
    #[must_use]
    pub fn calls(&self) -> usize {
        self.connections
            .len()
            .checked_add(self.links.len())
            .expect("bounded calls")
            .checked_add(self.lifecycle.len())
            .expect("bounded calls")
            .checked_add(self.pages.len())
            .expect("bounded calls")
            .checked_add(self.waiting.len())
            .expect("bounded calls")
            .checked_add(self.pending.len())
            .expect("bounded calls")
            .checked_add(self.playground_reads.len())
            .expect("bounded calls")
            .checked_add(self.starting.len())
            .expect("bounded calls")
            .checked_add(self.adopting.len())
            .expect("bounded calls")
            .checked_add(self.watches.len())
            .expect("bounded calls")
    }
    pub fn kept_json(&mut self, json: bool) {
        self.json = json;
    }
    #[must_use]
    pub fn playground_read_pending(&self) -> bool {
        self.playground_reads.pending()
    }
    #[must_use]
    pub fn next_deadline(&self) -> Option<Time> {
        let mut next = lifecycle::next_deadline(self).into_iter().chain(self.playground_reads.next_deadline()).min();
        for watch in self.watches.values() {
            if let Some(deadline) = watch.deadline {
                next = Some(match next {
                    Some(old) => deadline.min(old),
                    None => deadline,
                });
            }
        }
        next
    }
}
#[must_use]
pub fn owns(name: &[u8]) -> bool {
    crate::checkpoint::owns(name)
        || name == READ.name
        || name == SET_UP.name
        || name == DEMO_START.name
        || name == REMOVE.name
        || name == PLAYGROUND_END.name
        || name == CONNECT.name
        || name == REPLACE.name
        || name == INSTALL.name
        || link_account::owns(name)
        || name == ACCEPT.name
        || name == REPOSITORIES.name
}
fn live(client: &Client) -> bool {
    let Some(doc) = client.document(Handle { asker: crate::RUNNER.asker(), number: 0 }) else { return false };
    doc.state == State::Live
}
pub fn call(
    state: &mut Forges,
    client: &Client,
    env: &Env<Limits>,
    called: Called,
    out: &mut Queue<Out>,
    parts: &dyn Parts,
    context: &Context,
) {
    let count = state.calls();
    if count >= usize::try_from(env.limits.tools.rows).expect("rows fit") {
        let printed = render::failure(b"call limit", called.json, 1);
        finish(called, printed, out);
    } else if live(client) {
        send(state, client, env, called, out, parts, context);
    } else {
        state.waiting.insert(called.call_number, called);
    }
}
pub fn ready(
    state: &mut Forges,
    client: &Client,
    env: &Env<Limits>,
    out: &mut Queue<Out>,
    parts: &dyn Parts,
    context: &Context,
) {
    if !live(client) {
        return;
    }
    state.playground_reads.ready(out);
    for _ in 0..state.waiting.len() {
        let Some((_, called)) = state.waiting.pop_first() else { break };
        send(state, client, env, called, out, parts, context);
    }
}
fn send(
    state: &mut Forges,
    client: &Client,
    env: &Env<Limits>,
    called: Called,
    out: &mut Queue<Out>,
    parts: &dyn Parts,
    context: &Context,
) {
    let tool = context.tools.get(usize::from(called.call.tool)).expect("parsed tool").name;
    if link_account::owns(tool) {
        link_account::send(state, env, called, tool, out, context);
        return;
    }
    if lifecycle::owns(&called.call, context) {
        lifecycle::send(state, env, called, out, context);
        return;
    }
    if repositories::owns(&called.call, context) {
        repositories::send(state, env, called, out, context);
        return;
    }
    if connection::owns(&called.call, context) {
        connection::send(state, client, env, called, out, context);
        return;
    }
    if called.value.is_some() || jig::argv::check(context.tools, &called.call, &env.limits.tools).is_err() {
        let printed = render::failure(b"invalid forge call", called.json, 1);
        finish(called, printed, out);
        return;
    }
    let number = (u64::from(called.call_number) << 32u32) | 2;
    let name = context.tools.get(usize::from(called.call.tool)).expect("parsed tool").name;
    if name == SET_UP.name
        && value(&called.call, 4).is_some()
        && (value(&called.call, 1).is_some() || value(&called.call, 2).is_some())
    {
        let printed = render::failure(b"--playground takes no --org or --repository", called.json, 1);
        finish(called, printed, out);
        return;
    }
    if name == SET_UP.name || name == DEMO_START.name {
        let intent = if name == SET_UP.name {
            let forge = u16::try_from(jig::call::number(&called.call, 0).unwrap_or(0)).expect("checked forge number");
            Some(intent(forge, &called.call, client))
        } else {
            None
        };
        if let Some(intent) = &intent
            && value(&called.call, 3).is_some()
            && let jig::call::Project::Name(name) = &intent.project
            && (name.is_empty()
                || name.len() > usize::try_from(env.limits.domain.forge.field_bytes).expect("field bound fits"))
        {
            let printed = setup_answer_print(
                intent.forge,
                SetUpAnswer::Outcome(SetUpOutcome::Refused(SetUpRefusal::Invalid)),
                called.json,
                false,
                &env.limits,
                parts,
                context,
            );
            finish(called, printed, out);
            return;
        }
        let request = match &intent {
            Some(intent) => setup_ask(intent, &env.limits),
            None => lifecycle::ask(temper_client_protocol_wire::v1::Request::StartPlayground, &env.limits),
        };
        let Some(request) = request else {
            let printed = render::failure(b"set up encoding failed", called.json, 1);
            finish(called, printed, out);
            return;
        };
        let key = Key { asker: Owner::Forge.asker(), number };
        let name = match &called.call.key {
            Some(name) => Some(crate::key::engine(name)),
            None => None,
        };
        state.pending.insert(key, SettingUp { intent, called: Some(called) });
        out.push(Out::Client { event: Event::Send { key, name, request } });
    } else {
        let waiting = jig::call::waiting(&READ, &called.call);
        let since = match value(&called.call, 0) {
            Some(Value::Digest(bytes)) => Some(Digest::from_bytes(*bytes)),
            _ => None,
        };
        let deadline = if waiting {
            let Some(Value::Duration(timeout)) = value(&called.call, 2) else { unreachable!("checked timeout") };
            Some(env.now.checked_add(*timeout).unwrap_or(Time::from_nanos(u64::MAX)))
        } else {
            None
        };
        let handle = Handle { asker: Owner::Forge.asker(), number };
        state.watches.insert(handle, Watching { called, setup: None, since, first: None, deadline });
        out.push(Out::Client {
            event: Event::Watch {
                handle,
                subject: domain::watch(&env.limits.domain.forge).expect("checked forge limits"),
            },
        });
    }
}
fn number_arg(call: &jig::call::Call) -> u64 {
    number(call, 0).expect("checked number")
}
fn finish(called: Called, printed: jig::Printed, out: &mut Queue<Out>) {
    out.push(Out::Printed { number: called.number, printed });
}
#[expect(clippy::too_many_arguments, reason = "shell-only answers keep their renderer beside the selected style")]
#[expect(clippy::too_many_lines, reason = "the forge's terminal and watch events share the same routing")]
pub fn told(
    state: &mut Forges,
    client: &Client,
    env: &Env<Limits>,
    told: &Told,
    out: &mut Queue<Out>,
    parts: &dyn Parts,
    context: &Context,
    shell: &dyn Parts,
) {
    if link_account::told(state, env, told, out, shell) {
        return;
    }
    if lifecycle::told(state, env, told, out, shell) {
        return;
    }
    if repositories::told(state, env, told, out, parts, context) {
        return;
    }
    if connection::told(state, env, told, out, parts, context) {
        return;
    }
    match told {
        Told::Kept { key, request } => restore(state, env, *key, request),
        Told::Answered { key, outcome } => {
            if let Some(mut starting) = state.starting.remove(key) {
                if let Some(adoption) = starting.value.answered(outcome) {
                    send_adoption(state, env, starting.called, adoption, starting.value.name, out);
                } else {
                    let mut operation = render::outcome::Operation::for_call(
                        &starting.value.ask(&env.limits.domain.forge).expect("admitted project name"),
                        context.tools.get(usize::from(starting.called.call.tool)).expect("parsed tool"),
                    );
                    operation.word = if connection::owns(&starting.called.call, context) {
                        b"forge-connect"
                    } else {
                        b"forge-setup"
                    };
                    let printed = render::outcome::print(
                        &operation,
                        outcome,
                        starting.called.json,
                        None,
                        &env.limits.tools,
                        parts,
                    );
                    finish(starting.called, printed, out);
                }
                return;
            }
            if let Some(adopting) = state.adopting.remove(key) {
                adopted(state, env, adopting, outcome, out, parts, context);
                return;
            }
            let Some(pending) = state.pending.remove(key) else { return };
            let json = match &pending.called {
                Some(called) => called.json,
                None => state.json,
            };
            let printed = match &pending.intent {
                Some(intent) => {
                    setup_print(intent.forge, outcome, json, pending.called.is_none(), &env.limits, parts, context)
                }
                None => {
                    let answer = demo::answer(outcome, &env.limits);
                    // Jig already reconnects and retries the kept key. If the engine no
                    // longer has the answer, only its playground row can settle the call.
                    if answer == Some(StartAnswer::Unknown)
                        && let Some(called) = pending.called
                    {
                        state.playground_reads.start(*key, called, live(client), out);
                        return;
                    }
                    let kept = pending.called.is_none();
                    match answer {
                        Some(answer) => demo::print(&answer, json, kept, &env.limits),
                        None => demo::unanswered(outcome, json, kept, &env.limits, shell),
                    }
                }
            };
            match pending.called {
                Some(called) if printed.status == 0 && pending.intent.is_some() => {
                    out.push(Out::Progress {
                        line: if called.json { render::outcome::newline(&printed.stdout) } else { printed.stdout },
                    });
                    watch_first(state, env, *key, called, pending.intent.expect("setup intent"), out);
                }
                Some(called) => finish(called, printed, out),
                None => out.push(Out::Kept { line: if printed.status == 0 { printed.stdout } else { printed.stderr } }),
            }
        }
        Told::Changed { handle } if state.watches.contains_key(handle) => {
            changed(state, client, env, *handle, out, parts, context);
        }
        Told::Ended { handle, why } if state.watches.contains_key(handle) => {
            let watch = state.watches.remove(handle).expect("active watch");
            let (why, status): (&[u8], u8) = match why {
                Why::Unknown => (b"unknown", 2),
                Why::NotAllowed => (b"not_allowed", 2),
                Why::SignedOut => (b"signed out", 1),
                Why::NotServed => (b"version not served", 1),
                Why::Limit => (b"watch table limit", 1),
                Why::SubjectEnded => (b"ended", 3),
            };
            let printed = render::failure(why, watch.called.json, status);
            finish(watch.called, printed, out);
        }
        Told::Page { handle, page } => state.playground_reads.page(*handle, page, client, env, out),
        Told::Link { .. }
        | Told::Dropped { .. }
        | Told::Pending { .. }
        | Told::Changed { .. }
        | Told::Ended { .. }
        | Told::Text { .. } => {}
    }
}
fn restore(state: &mut Forges, env: &Env<Limits>, key: Key, request: &jig_client::Ask) {
    let jig_client::Ask::Family { scope: jig_client::contract::Scope::Deployment, record } = request else {
        return;
    };
    if record.family != temper_client_protocol_wire::FORGE
        || record.version != temper_client_protocol_wire::CLIENT_VERSION
    {
        return;
    }
    let Some(limits) = temper_client_domain_forge::forge::wire_limits(&env.limits.domain.forge) else { return };
    let Some(request) = temper_client_protocol_wire::decode_requesting(&record.bytes, &limits) else { return };
    let intent = match request.request {
        temper_client_protocol_wire::v1::Request::SetUp(request) => {
            let first = match request.first {
                temper_client_protocol_wire::v1::SetUpFirst::Empty(first) => first,
                temper_client_protocol_wire::v1::SetUpFirst::Copies(_)
                | temper_client_protocol_wire::v1::SetUpFirst::Nothing => return,
            };
            Some(Intent {
                playground: first.playground,
                forge: making_number(&request.forge),
                org: first.org,
                project: jig::call::Project::Name(first.repository.clone()),
                repository: first.repository,
            })
        }
        temper_client_protocol_wire::v1::Request::StartPlayground => None,
        temper_client_protocol_wire::v1::Request::RemoveForge(_)
        | temper_client_protocol_wire::v1::Request::SetDial(_)
        | temper_client_protocol_wire::v1::Request::Overturn(_)
        | temper_client_protocol_wire::v1::Request::Looked(_)
        | temper_client_protocol_wire::v1::Request::FileFinding(_)
        | temper_client_protocol_wire::v1::Request::AnswerFinding(_)
        | temper_client_protocol_wire::v1::Request::HandFinding(_)
        | temper_client_protocol_wire::v1::Request::TriageFinding(_)
        | temper_client_protocol_wire::v1::Request::Checkpoint
        | temper_client_protocol_wire::v1::Request::TryAccount(_)
        | temper_client_protocol_wire::v1::Request::Dismiss(_)
        | temper_client_protocol_wire::v1::Request::DismissMaking(_)
        | temper_client_protocol_wire::v1::Request::MakeRepository(_)
        | temper_client_protocol_wire::v1::Request::EndPlayground
        | temper_client_protocol_wire::v1::Request::WelcomeRepository(_)
        | temper_client_protocol_wire::v1::Request::Reachable(_)
        | temper_client_protocol_wire::v1::Request::Reserved24
        | temper_client_protocol_wire::v1::Request::WriteWays(_)
        | temper_client_protocol_wire::v1::Request::Attend(_)
        | temper_client_protocol_wire::v1::Request::AcceptOffer(_)
        | temper_client_protocol_wire::v1::Request::TierAct(_)
        | temper_client_protocol_wire::v1::Request::FollowAct(_)
        | temper_client_protocol_wire::v1::Request::Adopt(_)
        | temper_client_protocol_wire::v1::Request::AdoptFirst(_)
        | temper_client_protocol_wire::v1::Request::Replace(_)
        | temper_client_protocol_wire::v1::Request::Connect(_)
        | temper_client_protocol_wire::v1::Request::Accept(_)
        | temper_client_protocol_wire::v1::Request::AddDevice(_)
        | temper_client_protocol_wire::v1::Request::RemoveDevice(_)
        | temper_client_protocol_wire::v1::Request::StartWork(_)
        | temper_client_protocol_wire::v1::Request::StartChat(_)
        | temper_client_protocol_wire::v1::Request::SendFile(_)
        | temper_client_protocol_wire::v1::Request::FilePiece(_)
        | temper_client_protocol_wire::v1::Request::StartTour(_)
        | temper_client_protocol_wire::v1::Request::MoveWork(_)
        | temper_client_protocol_wire::v1::Request::Install(_)
        | temper_client_protocol_wire::v1::Request::LinkClient(_)
        | temper_client_protocol_wire::v1::Request::LinkAccount(_) => return,
    };
    state.pending.insert(key, SettingUp { intent, called: None });
}
// MeProject does not expose a home, and forge-setup reads only me and forges.
// A taken home can therefore be discovered only by the adoption's refusal.
fn adopted(
    state: &mut Forges,
    env: &Env<Limits>,
    mut adopting: Adopting,
    outcome: &Outcome,
    out: &mut Queue<Out>,
    parts: &dyn Parts,
    context: &Context,
) {
    if adopting.adoption.home && adoption_refused(outcome, &env.limits) {
        adopting.adoption.home = false;
        let request = temper_client_domain_forge::forge::ask(&adopting.adoption, &env.limits.domain.forge)
            .expect("the admitted adoption with only home cleared still encodes");
        let name = temper_client_domain_forge::forge::first_repository_key(adopting.adoption.forge, true);
        let key = Key { asker: Owner::Forge.asker(), number: (u64::from(adopting.called.call_number) << 32u32) | 4 };
        state.adopting.insert(key, adopting);
        out.push(Out::Client { event: Event::Send { key, name: Some(name), request } });
    } else {
        let mut printed = crate::forge::print(
            &adopting.adoption,
            outcome,
            adopting.called.json,
            false,
            crate::forge::Unread::Unsaid,
            &env.limits,
            parts,
            context,
        );
        if printed.status == 0 {
            let project = u64::from(adopting.adoption.project);
            let mut measure = Text::measure();
            project_answer(&mut measure, adopting.called.json, project, &adopting.project_name, &printed.stdout);
            let mut text = Text::writing_exact(measure);
            project_answer(&mut text, adopting.called.json, project, &adopting.project_name, &printed.stdout);
            printed.stdout = text.finish();
            if printed.stdout.len() > usize::try_from(env.limits.tools.text).expect("text fits") {
                printed = render::failure(b"result limit", adopting.called.json, 1);
            }
        }
        finish(adopting.called, printed, out);
    }
}
fn project_answer(out: &mut Text, json: bool, project: u64, name: &[u8], bytes: &[u8]) {
    out.put(if json { b"{\"project\":" } else { b"project: " });
    out.number(project);
    if !json {
        out.put(" · ".as_bytes());
        out.put(name);
    }
    out.put(if json { b",\"outcome\":" } else { b"\n" });
    out.put(bytes);
    if json {
        out.put(b"}");
    }
}
fn adoption_refused(outcome: &Outcome, limits: &Limits) -> bool {
    let Outcome::Answered(answer) = outcome else { return false };
    temper_client_domain_forge::forge::answer(&limits.domain, answer)
        == Some(temper_client_domain_forge::forge::Answer::ForgeRefused(
            temper_client_domain_forge::forge::Reason::Refused,
        ))
}
fn document(client: &Client, handle: Handle, limits: &Limits) -> Option<domain::Document> {
    let Latest::Family(record) = client.document(handle)?.latest? else { return None };
    domain::decoded(record, limits.domain.forge)
}
fn changed(
    state: &mut Forges,
    client: &Client,
    env: &Env<Limits>,
    handle: Handle,
    out: &mut Queue<Out>,
    parts: &dyn Parts,
    context: &Context,
) {
    let Some(doc) = client.document(handle) else { return };
    if doc.state != State::Live {
        return;
    }
    let Some((rows, _, full, _)) = document(client, handle, &env.limits) else {
        let watch = state.watches.remove(&handle).expect("active watch");
        out.push(Out::Client { event: Event::Unwatch { handle } });
        let printed = render::failure(b"forges document decoding failed", watch.called.json, 1);
        finish(watch.called, printed, out);
        return;
    };
    if state.watches.get(&handle).expect("active watch").setup.is_some() {
        setup_changed(state, client, env, handle, &rows, out, context);
        return;
    }
    let watch = state.watches.get_mut(&handle).expect("active watch");
    let Some(digest) = digest(&rows, &full, &env.limits) else {
        let printed = render::failure(b"result limit", watch.called.json, 1);
        complete(state, handle, printed, out);
        return;
    };
    let condition = match value(&watch.called.call, 1) {
        Some(Value::Text(bytes)) => Some(bytes.as_ref()),
        _ => None,
    };
    let verdict = match condition {
        Some(b"changed") => Some(watch.first.is_some() && jig::wait::met(watch.since, watch.first, digest, None)),
        Some(condition) => Some(holds(&rows, condition)),
        None => None,
    };
    let met = jig::wait::met(watch.since, watch.first, digest, verdict);
    if watch.deadline.is_none() || met {
        let printed = print_document(
            Some(&rows),
            &full,
            env.wall,
            watch.called.json,
            match watch.deadline {
                Some(_) => Some(true),
                None => None,
            },
            &env.limits,
            parts,
            context,
        );
        complete(state, handle, printed, out);
    } else if watch.first.is_none() {
        watch.first = Some(digest);
    }
}
fn complete(state: &mut Forges, handle: Handle, printed: jig::Printed, out: &mut Queue<Out>) {
    let watch = state.watches.remove(&handle).expect("active watch");
    out.push(Out::Client { event: Event::Unwatch { handle } });
    finish(watch.called, printed, out);
}
pub fn fire(
    state: &mut Forges,
    client: &Client,
    env: &Env<Limits>,
    out: &mut Queue<Out>,
    parts: &dyn Parts,
    context: &Context,
) {
    lifecycle::fire(state, env, out);
    state.playground_reads.fire(env.now, live(client), out);
    let mut next = None;
    for _ in 0..state.watches.len() {
        let entry = match next {
            None => state.watches.first_key_value(),
            Some(handle) => {
                state.watches.range((core::ops::Bound::Excluded(handle), core::ops::Bound::Unbounded)).next()
            }
        };
        let Some((&handle, watch)) = entry else { break };
        next = Some(handle);
        if let Some(deadline) = watch.deadline
            && deadline <= env.now
        {
            let document = document(client, handle, &env.limits);
            let (rows, full) = match &document {
                Some((rows, _, full, _)) => (Some(rows.as_ref()), full.as_ref()),
                None => (None, [].as_slice()),
            };
            let printed =
                print_document(rows, full, env.wall, watch.called.json, Some(false), &env.limits, parts, context);
            complete(state, handle, printed, out);
        }
    }
}
#[must_use]
pub fn holds(rows: &[Row], condition: &[u8]) -> bool {
    if condition == b"settled" {
        for row in rows {
            for making in &row.makings {
                if !crate::making::settled(making) {
                    return false;
                }
            }
            if !settled(&row.connection) {
                return false;
            }
        }
        return true;
    }
    let (digits, made) = match condition.strip_prefix(b"made:") {
        Some(digits) => (digits, true),
        None => match condition.strip_prefix(b"connected:") {
            Some(digits) => (digits, false),
            None => return false,
        },
    };
    let mut number = 0u16;
    if digits.is_empty() {
        return false;
    }
    for byte in digits {
        if !byte.is_ascii_digit() {
            return false;
        }
        let Some(next) = number.checked_mul(10) else {
            return false;
        };
        let Some(next) = next.checked_add(u16::from(byte.checked_sub(b'0').expect("ASCII digit"))) else {
            return false;
        };
        number = next;
    }
    for row in rows {
        if row.number == number {
            if made {
                return match &row.first {
                    Some(first) => match first.state {
                        FirstState::Made { .. } => true,
                        FirstState::Making | FirstState::Failed { .. } => false,
                    },
                    None => false,
                };
            }
            return match &row.connection {
                Connection::Connected { .. } => true,
                Connection::NotConnected
                | Connection::NotSetUp
                | Connection::SettingUp { .. }
                | Connection::SetUpFailed { .. }
                | Connection::Connecting
                | Connection::Stopped { .. } => false,
            };
        }
    }
    false
}

// Ten containers include a wait result and a making failure's refused reason.
// Reads and digests share the wait's bound.
const ROWS_JSON_DEPTH: u32 = 10;

fn encode_identity(row: &Row, out: &mut Encoder) {
    out.key(b"number");
    out.unsigned(u64::from(row.number));
    out.key(b"host");
    out.string(&row.host);
}
fn text_identity(row: &Row, out: &mut Text) {
    out.put(b"forge ");
    out.number(u64::from(row.number));
    out.put(b" \xc2\xb7 host: ");
    out.put(&row.host);
}

#[expect(clippy::too_many_lines, reason = "one forge row keeps its public fields together; client/ctl/areas.md")]
fn encode_rows(rows: &[Row], full: &[domain::FullTable], digest: Option<Digest>, out: &mut Encoder) {
    out.object_start();
    out.key(b"forges");
    out.array_start();
    for row in rows {
        out.object_start();
        encode_identity(row, out);
        out.key(b"kind");
        out.string(match row.kind {
            domain::Kind::Forgejo => b"forgejo",
            domain::Kind::GitHub => b"github",
        });
        out.key(b"read_only");
        out.boolean(row.read_only);
        out.key(b"mode");
        out.string(words::forge_mode(row.mode));
        out.key(b"offer");
        out.string(match row.offer {
            Offer::NotOffered => b"not_offered",
            Offer::NotUnderTheBox => b"not_under_the_box",
            Offer::Offered => b"offered",
        });
        out.key(b"state");
        match &row.connection {
            Connection::NotConnected => out.string(b"not_connected"),
            Connection::NotSetUp => out.string(b"not_set_up"),
            Connection::SettingUp { step } => {
                out.string(b"setting_up");
                if let Some(step) = step {
                    out.key(b"step");
                    out.string(match step {
                        Step::Fetch => b"fetch",
                        Step::Prepare => b"prepare",
                        Step::Run => b"run",
                        Step::Source => b"source",
                    });
                }
            }
            Connection::SetUpFailed { why, .. } => {
                out.string(b"set_up_failed");
                out.key(b"why");
                out.string(why);
            }
            Connection::Connecting => out.string(b"connecting"),
            Connection::Connected { id, login } => {
                out.string(b"connected");
                out.key(b"id");
                out.unsigned(*id);
                out.key(b"login");
                out.string(login);
            }
            Connection::Stopped { reason } => {
                out.string(b"stopped");
                out.key(b"reason");
                out.string(reason);
            }
        }
        out.key(b"installations");
        out.array_start();
        for installation in &row.installations {
            out.object_start();
            out.key(b"id");
            out.unsigned(installation.id);
            out.key(b"account");
            match &installation.account {
                Some(account) => {
                    out.object_start();
                    out.key(b"id");
                    out.unsigned(account.id);
                    out.key(b"login");
                    out.string(&account.login);
                    out.object_end();
                }
                None => out.null(),
            }
            out.key(b"suspended");
            out.boolean(installation.suspended);
            out.key(b"stray");
            out.boolean(installation.stray);
            out.object_end();
        }
        out.array_end();
        out.key(b"ended");
        match &row.ended {
            Some(why) => out.string(why),
            None => out.null(),
        }
        out.key(b"starts_with");
        match &row.starts_with {
            domain::StartsWith::Repository => out.string(b"repository"),
            domain::StartsWith::Copies { addresses } => {
                out.string(b"copies");
                out.key(b"copies");
                out.array_start();
                for address in addresses {
                    out.string(address);
                }
                out.array_end();
            }
            domain::StartsWith::Nothing => out.string(b"nothing"),
        }
        out.key(b"first");
        match &row.first {
            Some(first) => first_json(first, out),
            None => out.null(),
        }
        out.key(b"makings");
        out.array_start();
        for making in &row.makings {
            crate::making::encode(making, out);
        }
        out.array_end();
        out.object_end();
    }
    out.array_end();
    if !full.is_empty() {
        out.key(b"full");
        out.array_start();
        for table in full {
            out.object_start();
            out.key(b"table");
            out.string(match table.table {
                domain::FullKind::Outbox => b"outbox",
                domain::FullKind::ReadAdmission => b"read_admission",
            });
            out.key(b"since");
            out.unsigned(table.since);
            out.key(b"words");
            out.string(&table.words);
            out.object_end();
        }
        out.array_end();
    }
    if let Some(digest) = digest {
        out.key(b"digest");
        out.string(&digest.hex());
    }
    out.object_end();
}
fn json_rows(
    rows: Option<&[Row]>,
    full: &[domain::FullTable],
    digest: Option<Digest>,
    met: Option<bool>,
    out: &mut Encoder,
) {
    if let Some(met) = met {
        out.object_start();
        out.key(b"forges");
        match rows {
            Some(rows) => encode_rows(rows, full, digest, out),
            None => out.null(),
        }
        out.key(b"met");
        out.boolean(met);
        if !met {
            out.key(b"why");
            out.string(b"timeout");
        }
        out.object_end();
    } else {
        encode_rows(rows.expect("read has rows"), full, digest, out);
    }
}
#[expect(clippy::too_many_arguments, reason = "the host supplies the table for the rows' next steps")]
fn text_rows(
    rows: Option<&[Row]>,
    full: &[domain::FullTable],
    now: skein_lib::Wall,
    digest: Option<Digest>,
    met: Option<bool>,
    out: &mut Text,
    parts: &dyn Parts,
    context: &Context,
) {
    for table in full {
        out.put(&domain::full_line(table, now, false));
        out.put(b"\n");
    }
    if let Some(rows) = rows {
        for row in rows {
            text_identity(row, out);
            out.put(b" \xc2\xb7 ");
            out.put(words::forge_kind(row.kind));
            out.put(b" \xc2\xb7 ");
            out.put(words::forge_mode(row.mode));
            out.put(b" \xc2\xb7 ");
            out.put(&words::forge_connection(row));
            if let Some(slug) = domain::slug(row) {
                out.put(b" \xc2\xb7 ");
                if row.installations.is_empty() {
                    out.put(&words::app_line(row).expect("GitHub App slug"));
                } else {
                    out.put(&words::lossy(slug));
                }
            }
            if let Some(last) = words::last_connect(row) {
                out.put(b" \xc2\xb7 ");
                out.put(&last);
            }
            if let Some(first) = &row.first {
                out.put(b" \xc2\xb7 ");
                out.put(&words::first_repository(first));
            } else {
                match row.starts_with {
                    domain::StartsWith::Repository => {}
                    domain::StartsWith::Copies { .. } | domain::StartsWith::Nothing => {
                        out.put(b" \xc2\xb7 no repository");
                    }
                }
            }
            for installation in &row.installations {
                out.put(b"\n  ");
                if installation.account.is_some() {
                    out.put(b"installation ");
                    out.number(installation.id);
                    out.put(b" \xc2\xb7 ");
                }
                out.put(&words::installation_words(installation));
                if installation.stray {
                    let mut next = Suggestion::new(context.tools, ACCEPT.name);
                    next.number(b"forge", u64::from(row.number));
                    next.number(b"installation", installation.id);
                    out.put(b" \xc2\xb7 ");
                    out.put(&next.print(parts, b"", ShellCall::Text));
                }
            }
            for making in &row.makings {
                out.put(b"\n  ");
                out.put(&crate::making::phrase(making));
            }
            out.put(b"\n");
        }
        if let Some(digest) = digest {
            out.put(b"digest: forges ");
            out.put(&digest.hex());
            out.put(b"\n");
        }
    }
    match met {
        Some(true) => out.put(b"met\n"),
        Some(false) => out.put(b"not met: timeout\n"),
        None => {}
    }
}
fn digest(rows: &[Row], full: &[domain::FullTable], limits: &Limits) -> Option<Digest> {
    let bounds = skein_json::writer::Limits { depth: ROWS_JSON_DEPTH, length: limits.tools.text };
    let mut measure = Encoder::measure(&bounds);
    encode_rows(rows, full, None, &mut measure);
    let mut out = Encoder::write(measure.measured().ok()?, &bounds);
    encode_rows(rows, full, None, &mut out);
    Some(Digest::of(&out.finish()))
}
#[must_use]
#[expect(clippy::too_many_arguments, reason = "print the supplied rows and wait result through the host renderer")]
pub fn print_document(
    rows: Option<&[Row]>,
    full: &[domain::FullTable],
    now: skein_lib::Wall,
    json: bool,
    met: Option<bool>,
    limits: &Limits,
    parts: &dyn Parts,
    context: &Context,
) -> jig::Printed {
    let digest = match rows {
        Some(rows) => match digest(rows, full, limits) {
            Some(digest) => Some(digest),
            None => return render::failure(b"result limit", json, 1),
        },
        None => None,
    };
    let bytes = if json {
        let bounds = skein_json::writer::Limits { depth: ROWS_JSON_DEPTH, length: limits.tools.text };
        let mut measure = Encoder::measure(&bounds);
        json_rows(rows, full, digest, met, &mut measure);
        let Ok(size) = measure.measured() else { return render::failure(b"result limit", json, 1) };
        let mut out = Encoder::write(size, &bounds);
        json_rows(rows, full, digest, met, &mut out);
        out.finish()
    } else {
        let mut measure = Text::measure();
        text_rows(rows, full, now, digest, met, &mut measure, parts, context);
        let mut out = Text::writing_exact(measure);
        text_rows(rows, full, now, digest, met, &mut out, parts, context);
        out.finish()
    };
    if bytes.len() > usize::try_from(limits.tools.text).expect("text fits") {
        return render::failure(b"result limit", json, 1);
    }
    jig::Printed {
        file: jig::FileEnd::Keep,
        status: if met == Some(false) { 3 } else { 0 },
        stdout: bytes,
        stderr: Box::default(),
    }
}
fn setup_remedy(parts: &dyn Parts, context: &Context) -> Box<[u8]> {
    let list = Suggestion::new(context.tools, READ.name).print(parts, b"", ShellCall::Text);
    let mut project = Suggestion::new(context.tools, b"project make");
    project.placeholder(b"name", b"NAME");
    let project = project.print(parts, b"", ShellCall::KeyPlaceholder);
    let mut repository = Suggestion::new(context.tools, crate::making::MAKE.name);
    repository.placeholder(b"project", b"PROJECT");
    repository.placeholder(b"forge", b"FORGE");
    repository.placeholder(b"repository", b"ORG/NAME");
    repository.word(b"until", b"adopted");
    let repository = repository.print(parts, b"", ShellCall::KeyPlaceholder);
    skein_lib::bytes::concat(&[
        b"One owned forge is offered; ",
        if context.mcp { b"" } else { b"read " },
        &list,
        b", then ",
        &project,
        b"; ",
        &repository,
    ])
}

fn setup_text(
    forge: u16,
    answer: &SetUpAnswer,
    kept: bool,
    limits: &Limits,
    out: &mut Text,
    parts: &dyn Parts,
    context: &Context,
) {
    if kept {
        out.put(b"kept: forge-setup ");
    }
    match answer {
        SetUpAnswer::Outcome(SetUpOutcome::SettingUp) => out.put(b"setting up\n"),
        SetUpAnswer::Outcome(SetUpOutcome::Refused(why)) => {
            out.put(b"refused: ");
            out.put(&words::set_up_refusal(*why));
            out.put(b"\n");
            if *why == SetUpRefusal::NotOffered {
                out.put(&setup_remedy(parts, context));
                out.put(b"\n");
            }
            if *why == SetUpRefusal::NotUnderTheBox && forge != 0 {
                out.put(words::UNDER_THE_BOX);
                out.put(b"\n");
            }
        }
        SetUpAnswer::Outcome(SetUpOutcome::Unknown) => out.put(b"unknown\n"),
        SetUpAnswer::EntranceRefused(why) => {
            render::acts::refusal(why.refusal(), &render::document::phrasebook(limits.tools.text), out);
            out.put(b"\n");
        }
    }
}
fn full_json(full: domain::ForgeFull, out: &mut Encoder) {
    out.key(b"table");
    out.string(match full.table {
        domain::ForgeTable::Forges => b"forges",
        domain::ForgeTable::SetupRuns => b"setup_runs",
    });
    out.key(b"figure");
    out.unsigned(u64::from(full.figure));
}
fn setup_json(forge: u16, answer: &SetUpAnswer, kept: bool, out: &mut Encoder, parts: &dyn Parts, context: &Context) {
    if kept {
        out.object_start();
        out.key(b"operation");
        out.string(b"forge-setup");
        out.key(b"outcome");
    }
    out.object_start();
    match answer {
        SetUpAnswer::Outcome(SetUpOutcome::SettingUp) => {
            out.key(b"setting_up");
            out.object_start();
            out.object_end();
        }
        SetUpAnswer::Outcome(SetUpOutcome::Refused(why)) => {
            out.key(b"refused");
            out.object_start();
            out.key(b"why");
            out.string(match why {
                SetUpRefusal::NotOffered => b"not_offered",
                SetUpRefusal::NotUnderTheBox => b"not_under_the_box",
                SetUpRefusal::Busy => b"busy",
                SetUpRefusal::Invalid => b"invalid",
                SetUpRefusal::Full(_) => b"full",
            });
            if let SetUpRefusal::Full(full) = why {
                full_json(*full, out);
            }
            out.object_end();
            if *why == SetUpRefusal::NotOffered {
                out.key(b"next");
                out.string(&setup_remedy(parts, context));
            }
            if *why == SetUpRefusal::NotUnderTheBox && forge != 0 {
                out.key(b"next");
                out.string(words::UNDER_THE_BOX);
            }
        }
        SetUpAnswer::Outcome(SetUpOutcome::Unknown) => {
            out.key(b"unknown");
            out.object_start();
            out.object_end();
        }
        SetUpAnswer::EntranceRefused(why) => {
            out.key(b"entrance_refused");
            out.object_start();
            out.key(b"refusal");
            render::document::refusal_json(why.refusal(), out);
            out.object_end();
        }
    }
    out.object_end();
    if kept {
        out.object_end();
    }
}
#[must_use]
pub fn setup_print(
    forge: u16,
    outcome: &Outcome,
    json: bool,
    kept: bool,
    limits: &Limits,
    parts: &dyn Parts,
    context: &Context,
) -> jig::Printed {
    let answer = match outcome {
        Outcome::Full { held, room_at } => {
            return render::answers_full(crate::DIAGNOSTIC_PREFIX, *held, *room_at);
        }
        Outcome::Answered(answer) => domain::answer(answer, &limits.domain.forge),
        Outcome::Unknown => Some(SetUpAnswer::Outcome(SetUpOutcome::Unknown)),
        Outcome::Held | Outcome::Limit | Outcome::Unconfirmed | Outcome::NotKept | Outcome::Unsent | Outcome::Lost => {
            let mut operation = render::outcome::Operation::of(
                &domain::ask(forge, b"work".as_slice().into(), b"hello".as_slice().into(), false, &limits.domain.forge)
                    .expect("checked limits"),
            );
            operation.word = b"forge-setup";
            if kept {
                return jig::Printed {
                    file: jig::FileEnd::Keep,
                    status: 1,
                    stdout: Box::default(),
                    stderr: render::outcome::kept(&operation, outcome, json, None, &limits.tools, parts),
                };
            }
            return render::outcome::print(&operation, outcome, json, None, &limits.tools, parts);
        }
    };
    let Some(answer) = answer else { return render::failure(b"set up answer decoding failed", json, 1) };
    setup_answer_print(forge, answer, json, kept, limits, parts, context)
}
fn setup_answer_print(
    forge: u16,
    answer: SetUpAnswer,
    json: bool,
    kept: bool,
    limits: &Limits,
    parts: &dyn Parts,
    context: &Context,
) -> jig::Printed {
    let status = match answer {
        SetUpAnswer::Outcome(SetUpOutcome::SettingUp) => 0,
        SetUpAnswer::Outcome(SetUpOutcome::Unknown | SetUpOutcome::Refused(_)) | SetUpAnswer::EntranceRefused(_) => 2,
    };
    let bytes = if json {
        let bounds = skein_json::writer::Limits { depth: 8, length: limits.tools.text };
        let mut measure = Encoder::measure(&bounds);
        setup_json(forge, &answer, kept, &mut measure, parts, context);
        let Ok(size) = measure.measured() else { return render::failure(b"result limit", true, 1) };
        let mut out = Encoder::write(size, &bounds);
        setup_json(forge, &answer, kept, &mut out, parts, context);
        let bytes = out.finish();
        if kept { render::outcome::newline(&bytes) } else { bytes }
    } else {
        let mut measure = Text::measure();
        setup_text(forge, &answer, kept, limits, &mut measure, parts, context);
        let mut out = Text::writing_exact(measure);
        setup_text(forge, &answer, kept, limits, &mut out, parts, context);
        out.finish()
    };
    if status == 0 {
        jig::Printed { file: jig::FileEnd::Keep, status, stdout: bytes, stderr: Box::default() }
    } else {
        jig::Printed { file: jig::FileEnd::Keep, status, stdout: Box::default(), stderr: bytes }
    }
}

fn settled(connection: &Connection) -> bool {
    match connection {
        Connection::SettingUp { .. } | Connection::Connecting => false,
        Connection::NotConnected
        | Connection::NotSetUp
        | Connection::SetUpFailed { .. }
        | Connection::Connected { .. }
        | Connection::Stopped { .. } => true,
    }
}

fn intent(forge: u16, call: &jig::call::Call, client: &Client) -> Intent {
    let playground = value(call, 4).is_some();
    let org = match value(call, 1) {
        Some(Value::Text(bytes)) => bytes.clone(),
        _ => {
            if playground {
                b"playground".as_slice().into()
            } else {
                b"work".as_slice().into()
            }
        }
    };
    let repository = match value(call, 2) {
        Some(Value::Text(bytes)) => bytes.clone(),
        _ => {
            if playground {
                b"widget".as_slice().into()
            } else {
                b"hello".as_slice().into()
            }
        }
    };
    let project = selected_project(value(call, 3), &repository, client);
    Intent { playground, forge, org, repository, project }
}
fn selected_project(value: Option<&Value>, repository: &[u8], client: &Client) -> jig::call::Project {
    use jig::call::Project;
    match value {
        Some(Value::Project(Project::Number(number))) => Project::Number(*number),
        Some(Value::Project(Project::Name(name))) => {
            let mut found = None;
            if let Some(me) = crate::forge::me(client) {
                for project in &me.projects {
                    if project.name.bytes() == name.as_ref() {
                        found = Some(project.project);
                        break;
                    }
                }
            }
            match found {
                Some(number) => Project::Number(number),
                None => Project::Name(name.clone()),
            }
        }
        _ => Project::Name(repository.into()),
    }
}
// Both ways of making a first repository finish through the same watch and Adopt.
fn watch_first(state: &mut Forges, env: &Env<Limits>, key: Key, called: Called, intent: Intent, out: &mut Queue<Out>) {
    let handle = Handle { asker: Owner::Forge.asker(), number: key.number };
    state.watches.insert(
        handle,
        Watching {
            called,
            setup: Some(intent),
            since: None,
            first: None,
            deadline: Some(env.now.checked_add(env.limits.tools.wait).unwrap_or(Time::from_nanos(u64::MAX))),
        },
    );
    out.push(Out::Client {
        event: Event::Watch { handle, subject: domain::watch(&env.limits.domain.forge).expect("checked forge limits") },
    });
}
fn admin_stop(stop: domain::AdminStop, out: &mut Text) {
    use domain::{AdminStop, SetupStage};
    match stop {
        AdminStop::NotAdmin => out.put(b"not a site admin"),
        AdminStop::Unmarked => out.put(b"unmarked bot login"),
        AdminStop::Other => out.put(b"admin connection stopped"),
        AdminStop::Refused { status, stage } => {
            out.put(b"admin request refused: ");
            out.number(u64::from(status));
            out.put(b" at ");
            out.put(match stage {
                SetupStage::Admin => b"admin",
                SetupStage::Bot => b"bot",
                SetupStage::Token => b"token",
                SetupStage::Org => b"organization",
                SetupStage::Repository => b"repository",
                SetupStage::File => b"starter workflow",
                SetupStage::App => b"app",
                SetupStage::Installation => b"installation",
                SetupStage::State => b"state",
            });
        }
    }
}
fn setup_changed(
    state: &mut Forges,
    client: &Client,
    env: &Env<Limits>,
    handle: Handle,
    rows: &[Row],
    out: &mut Queue<Out>,
    context: &Context,
) {
    let watch = state.watches.get_mut(&handle).expect("active setup watch");
    let intent = watch.setup.as_mut().expect("setup intent");
    resolve_forge(intent, &watch.called.call, rows, context);
    for row in rows {
        if row.number != intent.forge {
            continue;
        }
        let mut failed = match &row.first {
            Some(first) => match first.state {
                FirstState::Failed { .. } => Some(words::first_repository(first)),
                FirstState::Making | FirstState::Made { .. } => None,
            },
            None => None,
        };
        if failed.is_none() {
            failed = match &row.connection {
                Connection::SetUpFailed { .. } | Connection::Stopped { .. } => Some(words::forge_connection(row)),
                Connection::NotConnected
                | Connection::NotSetUp
                | Connection::SettingUp { .. }
                | Connection::Connecting
                | Connection::Connected { .. } => None,
            };
        }
        if failed.is_none()
            && let Some(stop) = row.ended_stop
        {
            let mut measure = Text::measure();
            admin_stop(stop, &mut measure);
            let mut text = Text::writing_exact(measure);
            admin_stop(stop, &mut text);
            failed = Some(text.finish());
        }
        if let Some(why) = failed {
            let printed = render::failure(&why, watch.called.json, 1);
            complete(state, handle, printed, out);
            return;
        }
        // Create completes before Connect; Adopt needs the forge able to answer.
        if let Some(First { state: FirstState::Made { .. }, .. }) = &row.first
            && let Connection::Connected { .. } = &row.connection
        {
            let watch = state.watches.remove(&handle).expect("active setup watch");
            out.push(Out::Client { event: Event::Unwatch { handle } });
            let intent = watch.setup.expect("setup intent");
            let project = match intent.project {
                jig::call::Project::Number(project) => project,
                jig::call::Project::Name(_) => 0,
            };
            let adoption = temper_client_domain_forge::forge::Adoption {
                project,
                forge: intent.forge,
                owner: intent.org,
                name: intent.repository,
                landing: b"main".as_slice().into(),
                role: temper_client_domain_forge::forge::Role::Owned,
                home: true,
                ci: true,
                prefix: b"temper/".as_slice().into(),
                checks: Box::default(),
            };
            match intent.project {
                jig::call::Project::Number(project) => {
                    let mut name = Box::default();
                    if let Some(me) = crate::forge::me(client) {
                        for row in &me.projects {
                            if row.project == project {
                                name = row.name.bytes().into();
                                break;
                            }
                        }
                    }
                    send_adoption(state, env, watch.called, adoption, name, out);
                }
                jig::call::Project::Name(name) => {
                    let value = temper_client_domain_forge::forge::start::StartIn::new(adoption, name);
                    let Some(request) = value.ask(&env.limits.domain.forge) else {
                        let printed = render::failure(b"project encoding failed", watch.called.json, 1);
                        finish(watch.called, printed, out);
                        return;
                    };
                    let name = temper_client_domain_forge::forge::start_project_key(intent.forge, 0);
                    // Slot 5 belongs to the pasted Connect; project creation gets its own key.
                    let key =
                        Key { asker: Owner::Forge.asker(), number: (u64::from(watch.called.call_number) << 32u32) | 6 };
                    state.starting.insert(key, Starting { called: watch.called, value });
                    out.push(Out::Client { event: Event::Send { key, name: Some(name), request } });
                }
            }
            return;
        }
    }
}
fn send_adoption(
    state: &mut Forges,
    env: &Env<Limits>,
    called: Called,
    adoption: temper_client_domain_forge::forge::Adoption,
    project_name: Box<[u8]>,
    out: &mut Queue<Out>,
) {
    let Some(request) = temper_client_domain_forge::forge::ask(&adoption, &env.limits.domain.forge) else {
        let printed = render::failure(b"adoption encoding failed", called.json, 1);
        finish(called, printed, out);
        return;
    };
    let name = temper_client_domain_forge::forge::first_repository_key(adoption.forge, false);
    let key = Key { asker: Owner::Forge.asker(), number: (u64::from(called.call_number) << 32u32) | 3 };
    state.adopting.insert(key, Adopting { project_name, called, adoption });
    out.push(Out::Client { event: Event::Send { key, name: Some(name), request } });
}
fn first_json(first: &First, out: &mut Encoder) {
    out.object_start();
    out.key(b"org");
    out.string(&first.org);
    out.key(b"repository");
    out.string(&first.repository);
    out.key(b"playground");
    out.boolean(first.playground);
    out.key(b"state");
    match first.state {
        FirstState::Making => out.string(b"making"),
        FirstState::Made { id } => {
            out.string(b"made");
            out.key(b"id");
            out.unsigned(id);
        }
        FirstState::Failed { step } => {
            out.string(b"failed");
            out.key(b"step");
            out.string(match step {
                domain::CreateStep::Admin => b"admin",
                domain::CreateStep::Org => b"org",
                domain::CreateStep::Repository => b"repository",
                domain::CreateStep::File => b"file",
            });
        }
    }
    out.object_end();
}

fn making_number(making: &temper_client_protocol_wire::v1::Making) -> u16 {
    use temper_client_protocol_wire::v1::Making;
    match making {
        Making::Kept(kept) => kept.forge,
        Making::New(_) => 0,
    }
}
fn setup_ask(intent: &Intent, limits: &Limits) -> Option<jig_client::Ask> {
    use temper_client_protocol_wire::v1 as w;
    let forge = if intent.forge == 0 {
        w::Making::New(w::NewForge { forge: w::ForgeAsk::Owned })
    } else {
        w::Making::Kept(w::Kept { forge: intent.forge })
    };
    let request = w::Request::SetUp(w::SetUp {
        forge,
        first: w::SetUpFirst::Empty(w::FirstEmpty {
            org: intent.org.clone(),
            repository: intent.repository.clone(),
            playground: intent.playground,
            sample: false,
        }),
    });
    lifecycle::ask(request, limits)
}

fn resolve_forge(intent: &mut Intent, call: &jig::call::Call, rows: &[Row], context: &Context) {
    if intent.forge == 0 {
        let mode = if context.tools.get(usize::from(call.tool)).expect("parsed tool").name == SET_UP.name {
            domain::Mode::Owned
        } else {
            domain::Mode::Managed
        };
        for row in rows.iter().rev() {
            if row.kind == domain::Kind::Forgejo
                && row.mode == mode
                && let Some(first) = &row.first
                && first.org == intent.org
                && first.repository == intent.repository
                && first.playground == intent.playground
                && !first.sample
            {
                intent.forge = row.number;
                break;
            }
        }
    }
}
