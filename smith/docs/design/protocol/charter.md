# The charter and the result

Provisional, 2026-10-07, revised 2026-10-21. Two records:

- **the charter:** how a run is set up (../domain/run-start.md, 1.1);
- **the result:** what a run declares to finish (domain/run.md, section 7).

They are a family of their own, `smith-charter`, versioned apart from the
channel. The party that decides runs writes the charter and reads the
result, and may not be the host: jig's engine writes charters that its
workers carry unread, and its version must be the one its agents read
(README.md, section 8).

## 1. In one page

- **One family, two records:** the charter, versioned, and the result,
  written in its charter's version.
- **Data, never code.** Everything a host shapes a run with is a value:
  - instructions;
  - brief sections;
  - tool families and host tools;
  - the result contract;
  - conventions;
  - a budget with a reserve to finish with;
  - the LLMs, each with its account, its window, its output and its
    prices;
  - the waiting time;
  - whether to resume;
  - the mode, Finite or Open.

  smith interprets no word of it, beyond the names it compares
  (domain/README.md, section 3).
- **Endpoints by name.** A charter names the endpoints its LLMs run on, and
  the agent's configuration says what each name is (agent.md). A charter
  holds no address and no credential: it names each LLM's account, and
  the host grants the account (channel.md, section 6).
- **Checked twice, in two places:**
  - **the codec** checks what a schema can check: bounds, tags, text;
  - **the domain** checks the rest at the entrance: an endpoint not
    configured, a window or output beyond its endpoint's declaration or
    too small for the agent's limits, text too large for a window's host
    part, a host tool named
    like one of smith's or named twice, a contract that cannot be met, a
    reserve its budget cannot hold (domain/run.md, section 4).
- **A writer needs only this crate.** It depends on no domain, no channel
  and no transport.

## 2. The charter

A versioned record (skein's `data/codec/README.md`, section 3):

- **mode:** `finite` or `open` (../domain/run-start.md, 1.1). Open requires `wait`
  and neither `deliver` nor `save`, or admission refuses MalformedCharter; its result
  contract stays bounded and validated;
- **conversation:** a boolean, false when left out: a Finite run in
  conversation, whose text replies wait and park as an Open run's do,
  keeping `finish`, `deliver` and `save`, its sub-agents taking `inspect`
  alone (../domain/run-messages.md, 1, *A Finite run in conversation*).
  Set on an Open charter, admission refuses MalformedCharter. An agent
  whose layout has no `conversation` is never sent a charter that sets
  it: the engine's conversion refuses that charter for it, as for
  `speed` below;
- **instructions:** text;
- **the brief:** a list of sections, each a title and its text, in order;
- **tools:**
  - the families granted: inspect, modify, shell, sub-agents. A
    sub-agent's share is not the charter's: the `sub_agent` call asks for
    `max_turns` and `max_seconds`, each clamped to what is left above the
    reserve; its spend share is the spend left above the reserve, never
    asked for (domain/run.md, 5.3; llm.md, section 3);
  - whether `wait` is granted;
  - whether `deliver` is granted mid-run, with a change's contract (2.1);
  - whether `save` is granted, a delivery with no checks, marked
    unchecked (../domain/run-delivery.md, 1.5): only with `deliver`, or admission
    refuses the grants;
  - the host tools, each declared with:
    - a name;
    - a description for the LLM;
    - its input's JSON Schema, as bytes;
    - its effect, read or write;
    - its deadline, as a duration;
    - `reserve`, a boolean granting it during Finite reserve completions;
      it grants no tool to Open final replies or to children;
  - the version of the host's tools contract these declarations were
    written in, `contract`, a `u16` from 1 that smith never reads: the
    host that answers the run's calls answers them by it, so a run
    outlives a change of its host's tools (temper's
    `protocol/wires.md`, 7), and the worker carries it on each call
    (jig's `domain/hosts/hub.md`, 8). A charter of version 4, written
    before it, reads as contract 1;
- **the result contract** (2.1);
- **conventions,** if any: the relative paths of the guide, `guide`,
  and of the hooks directory, `hooks`, whose `deliver` and `finish` are
  a writable directory's checks, each for its moment, where the
  directory holds it (../domain/run-delivery.md, 1.1). Without
  conventions, smith's defaults apply, `AGENTS.md` and `.smith/hooks`;
  `hooks` absent is `.smith/hooks` too;
- **the checks' bound,** optional, a duration from 1 second to 1 day:
  the wall bound each delivery check is given in place of the agent's
  `check_timeout`, cut at the run's end as every check is
  (../domain/run-delivery.md, 1.1). Without it, `check_timeout`. A bound outside
  that range is a malformed charter, refused at the entrance. Admission
  reads `check_timeout` alone for the reserve (../domain/budget.md, 1);
- **more,** optional, at most 1,024 bytes of text, the charter's last
  field, none where left out: the host's words offering its sub-agents
  models beyond the LLMs below, which smith appends to its sub-agent
  offer unread (../domain/run.md, 5.3). With it, a `sub_agent` call
  naming a model the charter doesn't list asks the host for that
  model's record (channel.md, sections 3 and 4); without it, such a
  call is refused as it always was. A host that sends no `more` gets
  the charter of before it, and a worker whose layout has no `more` is
  sent none (jig's `domain/hosts/charters.md`, 3);
- **the budget** (../domain/budget.md):
  - turns, a generous loop guard;
  - spend, in the host's unit;
  - wall time, as a duration;
  - **the reserve,** `reserve { turns, time }`: what main keeps to finish
    with. Children and ordinary work draw only on what is left above it,
    and when that is spent the run winds down on the reserve. Its spend
    is derived from its turns at the main model's most costly completion,
    and is not a field. A writer that has no reason to choose gives the
    documented default, which is the product's presets'
    (`../shell/README.md`);
- **the LLMs:**
  - the main session's;
  - those sub-agents may use, each named by its model, once; with
    `more`, a sub-agent may run on one more the host gives at its call,
    an LLM of this same form (channel.md, section 3).

  Each LLM has:
  - an endpoint's name;
  - **`account`,** optional: the `u32` the host's grants for it are
    named by (channel.md, section 6), a name the host chooses, sparse
    and never an index. The start carries a grant for each LLM's
    account, and the grant's value says whether the LLM runs on its
    endpoint's dialect or on its endpoint's program (programs.md,
    section 3). LLMs may share an account. An LLM without one runs on
    its endpoint's dialect, for an endpoint that takes no credential,
    such as a local model: the start carries no grant for it, and its
    calls carry no credential. No grant stands for no credential, and
    no grant's value is empty;
  - a model, a name within its bound, which the agent takes from here and
    checks against no list (agent.md, section 4);
  - **`effort`,** optional: the reasoning effort its completions ask
    for, any within its bound; without it, the provider's default. It is fixed for the
    conversation's life and may differ in the next activation
    (domain/session.md, section 3);
  - **`speed`,** optional: the speed its completions ask the provider to
    serve them at, where its writer gives one: its name, as the provider
    takes it, 1 to 32 bytes of lower-case letters, digits, `-` and `_`;
    at most two other such names (`also`) the provider may report it
    served under, as OpenAI reports Fast as `priority`; and its prices,
    of the same form as the LLM's below, which price a completion it
    serves (domain/session.md, section 6). Without it, the provider's
    default speed, at the LLM's prices: a charter that gives none is the
    charter of before speeds. Every completion of the LLM, main's or a
    sub-agent's, compaction included, asks for it, for the
    conversation's life, as for `effort` (skein's `llm/wire.md`, 1.7
    and 1.8). On Claude Code's program it is `fast` or none
    (programs-claude-code.md, 1.1), and on another program none: any
    other is an invalid start, naming the speed and the program in the
    agent's refusal (the channel's `llm`, which carries no names, as for
    an output above its declaration below). A rate
    or unit of zero is refused at the entrance, as the LLM's are. An
    agent whose layout has no `speed` is never sent one: the engine's
    conversion refuses that charter for it, and the run waits for a
    worker on a build that has it (jig's `protocol/channel/layouts.md`,
    5.1);
  - **`context_reference`:** optional display-only tokens for ordinary turns
    (`transcript.md`, 2); none or zero uses the model's configured `window`.
    It does not take part in admission, budgeting or compaction;
  - **`window`:** its usable input tokens, the most one prompt may hold,
    with a completion's output beside it (limits.md, 2.1). The session
    compacts its conversation before a prompt would pass it
    (../domain/session-context.md, section 1);
  - **`output`:** the most output tokens a completion may have, thinking
    included. It is sent where the dialect takes it, its budget reserves
    it before each completion (../domain/budget.md), and the window
    above its threshold holds it (limits-derivation.md, 1.9);
  - its prices: positive integer amounts per a positive number of
    tokens, for input, cached input, output and, optionally, cache
    writes. Without a cache-write rate, cache writes are priced at the
    input rate (domain/session.md, section 6). A rate of zero is refused
    at the entrance (../domain/budget.md).

  `window` and `output` are the effective values the host chose, at most
  what the agent's configuration declares for the endpoint (limits.md,
  section 2.1), so the domain enforces the host's choice. An LLM a saved
  window names that this charter doesn't take its window, output and
  prices from main's, for that window's compaction;
- **waiting:** how long the run may wait for a message before it parks, as a
  duration;
- **resume:** whether the main session opens from the transcript in the
  start.

### 2.1 The result contract

A contract allows any of four forms (domain/run.md, 7.1):

- **a report:** the most bytes of its text, and its required fields;
- **verdicts:** a closed list of labels. Each label has:
  - the most bytes of its text;
  - its required fields;
  - its items: the fewest and the most, and the kinds allowed, each kind
    with its required fields;
- **a change:** its required fields, and whether the checks must pass;
- **a failure:** the most bytes of its reason, and its required fields.

A required field is a name and the most bytes of its value. Names of
labels, kinds and fields are the host's, compared byte for byte. A
field may be marked **optional**: the agent may leave it out, and the
result or delivery then carries no field of that name; given, it is
judged as a required one's value is. A charter written before fields
could be optional reads each as required. temper's chat delivers with an
optional `way` (temper's `temper/docs/design/domain/copies/offers.md`, 2).

A field may carry a **line**, at most 512 bytes of text with no control
character, none where left out: what the field is for, in the host's
words. smith never reads it: it prints it after the field's bounds
wherever it describes the field to the LLM, in the description of the
field's property in the `deliver` and `finish` tools' schemas and in the
prompt's list of the contract's fields (llm.md, 3), so that the LLM
meets the field's purpose where it fills it. A charter written before
lines reads each field with none, and a worker or an agent whose layout
has no line is sent the charter without them, its fields described as
before. temper's chat gives its `wake` a line (temper's
`temper/docs/design/domain/copies/wake.md`, 6).

## 3. The result

Written by the agent in its charter's version, and read by the charter's
writer (domain/run.md, 7.1):

- **its form:** report, verdict, change or failure;
- **its label,** for a verdict;
- **its text:** a report's text, a verdict's text or a failure's reason;
- **its fields,** each a name and text;
- **its items,** each a kind and its fields.

A change's result carries its fields. What the delivery made, the host
already has from the delivery's own answer (channel.md, section 3).

## 4. Text and JSON

- **Text is UTF-8,** checked when decoded: every field that reaches an LLM,
  and every name the LLM may echo.
- **A host tool's input schema** is JSON, kept as bytes and bounded. The
  agent's protocol layer checks that it is a JSON object within its bound
  before offering it to a provider, and passes it on as it came (llm.md).
  smith never reads its meaning.

## 5. Versions

The charter's version is frozen at 5, and a layout is its text's
fingerprint (README.md, section 8).

- **The charter's first field is its version.** The agent reads its one
  version and refuses any other as an invalid start (domain/run.md,
  section 4). The agent translates nothing: a host that speaks to agents
  of other builds, jig's engine, converts the charter to the agent's
  layout before the start, and the result back, by plans from both
  texts (jig's `protocol/channel/layouts.md`, 2.1).
- **A charter that does not decode** in the version the agent reads is an
  invalid start too, with a reason of its own: its writer has a bug to
  fix, where another version needs a writer and an agent of the same
  release.
- **The result is written in the charter's version,** so the charter's
  writer reads what it asked for.
- **A writer writes the version of its release.** `smith check` prints the
  version an agent reads (`../shell/README.md`), so a writer and its
  agents that differ find out before a run.
- **Version 5 is the one,** frozen. Both versioned records, Charter and
  RunResult, carry family version 5, and the crate keeps no older text:
  a change of the charter is a change of its layout in its current
  text, which a host converts as above. Any other version is refused,
  with no decoder of its own.

## 6. Limits

The schema's bounds are the vocabulary's ceilings. The agent's limits are
derived from its configuration's declared quantities and policy values,
at most those ceilings, which startup checks (limits.md, section 4). The
domain's `Limits` check the charter as a whole at the entrance:

- the bytes it owns;
- its sections, host tools, verdicts, items and fields;
- its budget and its waiting time, against the agent's ceilings;
- its reserve, within its budget: fewer turns and less time than the
  budget's, and a derived spend within its spend;
- each LLM's `window` and `output`, at most what the configuration
  declares for its model, leaving at least the room the agent's limits
  were derived for, and a spare that is not negative (limits-derivation.md, 1.9, and limits.md, 4
  ). A negative spare is a model entry whose `window` cannot hold
  its `output` above the threshold, so it is refused as a window or an
  output above its declaration is: an invalid start naming the model
  (the channel's `llm`, which carries no bound), with no refusal of its
  own;
- its instructions, brief and host tools, including the names and prose added
  to its reserve note, with a guide at its bound for each of the start's
  directories, within a window's host part
  (limits-derivation.md, 1.9).

A writer that keeps within the ceilings writes a charter every agent can
decode. Whether a given agent admits it is the agent's limits' decision,
and a refusal names what was too large.

## 7. What the domain is owed, and what skein owes

- **The domain is owed** a charter translated into `smith-domain-run`'s
  entities by `smith-protocol-channel`, with each endpoint's name resolved
  through the agent's configuration, and a result translated back.
- **skein owes** the codec generator and `skein-codec` (skein's
  `data/codec/README.md`).

## 8. The world

- **The codec:**
  - records-only drift (skein's
    `data/codec/golden.md`, section 1); tests build values with
    public fields or take fixed-rule values from the embedded current
    text, without stored golden bytes or generated test targets;
  - each decoder fuzzed.
- **The domain's entrance,** from encoded charters:
  - each refusal of domain/run.md, section 4;
  - an endpoint name the configuration lacks;
  - a model name supplied only by the charter, admitted on a configured endpoint;
  - a window or an output above its endpoint's declaration, or leaving
    less room than the limits assume,
    or a negative spare, refused as `llm`, and one whose spare is zero,
    admitted;
  - text past a window's host part;
  - a reserve its budget cannot hold;
  - an LLM's account the start carries no grant for, and a program
    source granted for a sub-agent's LLM;
  - an LLM with no account, admitted with no grant;
  - a charter in a version the agent does not read.
- **For a host:** a writer's own tests encode every charter it writes and
  check that smith's codec and entrance admit it, as temper's
  `domain/agent/README.md`, section 7, plans.

## 10. Open questions

- **Conventions' home:** in the charter, as here, or in the agent's
  configuration with the charter overriding (domain/run.md, section 13).
- **A sub-agent's own contract,** if sub-agents get one (domain/run.md,
  section 13).
