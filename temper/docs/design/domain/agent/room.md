# A charter's room

2026-11-16. A run's first request carries its charter's text, its brief and
its host tools' declarations, and two bounds hold them: smith's host part,
in rendered bytes (1), and the charter allowance the engine fits a charter
to, in decoded ownership and in encoded bytes (2). This document says how
the engine fits a brief to what the rest leaves, what a refusal names when
the rest alone doesn't fit (3), and how a charter is checked before a run
meets it, by one measure the start, the settings' entrances and the
check of a project's words share (4). The tools themselves are `tools.md`'s; this is written from
`../../draft/archive/tools-by-role.md`, 6.

## 1. The host part's budget

smith refuses a run whose host part (its host tools, instructions, brief,
and finish and deliver schemas) passes its bound, the room of the agent's
smallest window (`charter.md`, 5), before any turn. The stock charters fit with the authorised brief, its task section a whole spec
(`../../protocol/configuration/limits.md`), and 1,472 bytes for 64 stock
sections' titles and framing (16 title bytes and 7 framing bytes each), it
leaves a margin at `temper-box init`'s models
(`../../protocol/configuration/README.md`, section 9); `temper-service`'s
step tests hold each stock charter's figures. A gathered brief spends what
the non-brief host part leaves. So a new host tool is offered only where a
family and the charter gate it, never to every run, and a charter's room
is measured before a tool joins it.

## 2. The allowance and the brief's fit

smith counts a run's brief in its host part, beside the charter's offered
tools, its instructions and the finish and deliver schemas. Before sending
an assignment, the engine fits gathered sections to its charter bound for
both the encoded charter, including framing, and its decoded ownership.

- **The allowance.** The bound is the smaller of the configured
  `hub.charter_bytes` and the charter allowance of the worker that
  receives it (`temper-engine-service-vocabulary`'s `charter_bound`), so
  the engine never sends a run a charter its worker would refuse: a worker
  refuses at decoding a charter whose ownership passes its smith
  `run_bytes`, before its own fit. Where the process has a local agent,
  that allowance is the agent's `run_bytes`, as a task read's room is its
  `host_reply_text` (`../routing.md`, 2). Where it doesn't know its
  worker's, it takes smith's at its floor, 65,536 (smith's `protocol/limits-derivation.md`,
  1.10): the smaller of the two defaults, and how the engine learns a
  remote worker's is `room.md`, section 5's. The cap stays 65,536 (the user,
  2026-11-16): a reasonable size for what a run is sent at once.
- **What stays whole.** Instructions, tools, contracts, models and run
  identity stay whole.
- **Text alone.** smith's charter and the worker wire take some of an
  assignment's fields as text (a section's title and body, a message's
  words, an answered call's text) and refuse the whole assignment for
  one that is not UTF-8. So `assignment::down` makes each field the
  engine fills from its records, and that a codec checks as UTF-8, text
  before it fits the brief: each byte that is not part of a UTF-8
  character becomes `?` (skein's `bytes::utf8_replaced`,
  `skein/docs/design/runtime/lib-bytes.md`, 1), the length kept, so every bound the field met
  still holds and the fit below cuts whole characters. UTF-8 is sent
  unchanged, and a field a codec carries as bytes is left as it is. The
  transcript tail keeps its own cut first (`text_tail`), and a source
  that knows what its bytes are names them instead, as a pull section
  names a file that is not text by its blob ids
  (`../forge/change/repairs.md`); this is the backstop for every other
  way a repository's or a tool's bytes reach a field: a CI log, a
  configured document, a dependency's result, a message. No field's
  bytes make an assignment unsendable as not UTF-8, and no refusal of
  `room.md`, section 3 names a reason `not UTF-8` for a field this covers.
- **The worker fits again.** The worker service also fits the brief after
  the workspace is prepared and before encoding the start, using the
  receiving run's limits and measured schema costs. It fits both rendered
  host room and the decoded charter ownership left after smith charges the
  prepared workspace against `run_bytes`, including resolved host paths and
  conflict paths. Smith supplies that remaining allowance through
  `charter_room`; temper keeps the incoming charter allowance too.
- **One fitter.** `temper-protocol-brief` owns the fitter, which the
  engine's translation, `temper-engine-smith`, and the worker service each
  link; the translation's typed start takes explicit receiving limits and
  fits the brief too.
- **How a brief is cut.** A brief already within each entrance's room is
  kept whole. Otherwise, fitting cuts bodies from the last section in the
  core's order, at UTF-8 boundaries, keeping each cut section's title and
  ending its body with its own line: `[cut N bytes; whole: READ]`. `N`
  counts original body bytes removed, excluding the added separator and
  cut line. `READ` is `read_ci` for `CI`, `read_issues` for `Pull request`
  and for `Reviews` (`tools.md`, *The forge's reads*), `read_docs` for `Home`, `recall` for `Notes`, `the task's
  plan` for `Plan`, and `the task's activity` for the other core sections;
  other titles use `read_docs or the task's activity`.
  - When a title and its minimum cut line cannot fit, whole trailing
    sections are omitted. One line records them, in their original order:
    `[N sections omitted: TITLE, TITLE; whole: the task's activity]`. It
    follows the last retained body, or stands in an untitled section if
    none remains, only when it fits without cutting more retained text. If
    even that line cannot fit, it is left out, down to an empty brief at
    zero room.
  - Fitting also keeps the charter within its admitted ownership
    allowance. No run is refused for its brief's size.
- **The rest alone past the bound.** If the non-brief host part or fixed
  declarations plus workspace alone exceed their receiving bound, smith's
  declaration refusal still applies. Where the charter without its brief
  passes the allowance at the engine, the start is refused there, naming
  what didn't fit (3).

## 3. A refusal names what didn't fit

An assignment the engine can't encode is refused before it is sent, and
the refusal says what didn't fit, never a bare "assignment cannot encode".

- **One typed reason** for jig's encoding and temper's: jig's `Unencoded`
  (jig's `protocol/channel/records.md`, 2), the field that didn't fit, the
  codec's reason where a codec refused it, its figure, the configured
  bound and the wire's ceiling, each where it is known. temper's fitting
  returns the same record, since temper's translation already names jig's
  engine-workers vocabulary for the event it builds; no temper type of its
  own carries it.
- **temper's fitting's fields.** `fitted_charter` and `assignment::down`
  (`temper-engine-service-vocabulary`'s `assignment.rs`) return
  `Result<_, Unencoded>`:

  | field | when | figure | bound | ceiling |
  |---|---|---|---|---|
  | `charter.fixed_owned` | the charter without its brief, in decoded ownership, passes the allowance (2) | its ownership | the allowance | jig's `assignment_charter` ceiling |
  | `charter.fixed_encoded` | the same, encoded | its encoded bytes | the allowance | the same |
  | `charter.owned`, `charter.encoded` | the charter with its fitted brief still passes it | its bytes | the allowance | the same |
  | `charter.ownership` | ownership's sum passes a `u64` | none | none | none |
  | a smith charter path (`HostTool.input`) | smith's encoding refuses the charter, its codec's reason beside it | none | none | none |
  | a worker wire path | the workspace's items don't encode, its codec's reason beside it | none | none | none |

  The ownership is checked before the encoding, as the fitting checks
  them, so the first that fails is named. Another refusal of smith's
  encoding names its own field in the same form (`charter.endpoints`).
- **Its words,** rendered by `Unencoded::words` in step code, with
  thousands' commas: `assignment cannot encode: charter.fixed_owned 82,884,
  bound 65,536, wire ceiling 67,108,864` (jig's
  `protocol/channel/records.md`, 2 fixes the form).
- **Where they go.**
  - The start's answer: `Workers::assignment`
    (`temper-engine-service-component`'s `workers.rs`) answers the invalid
    start, cause other, with these words as its `why`, as jig's component
    answers its own (jig's `protocol/channel/records.md`, 2).
  - The engine's log: the root keeps a refused start's diagnostic and the
    shell prints it as a run-refusal line (`temper-engine-shell`'s
    `lines.rs`), whole, since the words are far within its bound.
  - The held task: the engine ends the attempt as a permanent failure
    with these words as its reason, within 128 bytes, cut with a marker
    (jig's `domain/hosts/hub.md`, 3), so a task held out of tries names
    the field and its figures.

## 4. Checked before a run meets it

### 4.1 The entrances

Jig's engine judges charter room at start and at the three settings
entrances (`ChangeSettings`, `ProposeSettings`, and a run's
`propose_settings`). It checks the rendered room (4.2) and fixed part
(4.3), returning a typed refusal that temper renders. Temper checks the
project files on retained revisions and pinned landing trees (4.6), and
room under limits that will only take effect at the next start. Both
judge the same wakes, costs, and models as the charter's runs carry:
jig's judge (`jig-domain-core-vocabulary`'s `charter_room::HostPart`) and
temper's (`temper-engine-domain-room`) each count a wake's phase's
models as 4.3 says.

- **As its runs carry it:** a charter is judged on each wake with its
  models as a run's charter of that wake carries them, the named part of
  that wake's phase (jig's `domain/tasks/models.md`, 6; 4.3), its
  resolution's (jig's `domain/engine/settings-catalogue.md`, 1, *A
  charter's models are names, resolved*): its named choices, withdrawn
  ones dropped, and no other model, `rest` or not; with `rest` and
  sub-agents, the offer's fixed line and `read_models`' declaration in
  their place (4.3). It is
  judged over the catalogue and limits it will meet: at the start the
  configured ones, then the restored ones; at an entrance those the
  change would make, the change's own items over the current settings.
  So a change of a model or of the limits alone is judged too, on each
  charter one of whose lists names the model or whose named part it
  moves, and a
  refusal for it names the item, as a charter item's does (below); a
  model no charter names meets no room, so adding, changing or
  withdrawing one never refuses a settings change, a landing of a
  project's charters or a start (`../../draft/model-offer.md`, 4).
  Judging the charter as set once priced fewer models than a run
  carried, which is how an engine's start admitted a charter the check
  of a project's words refused; every entrance and a run now count the
  same named part.
- **Overlays.** An item setting an overlay is judged on the charter it
  makes over the charter's current default (jig's
  `domain/engine/overlays.md`, 1).
- **Start.** Both checks run over the configured charters and catalogue.
  Once settings are restored, both checks run over the effective charters
  with the restored catalogue. An overlay uses the supplied default, so a
  release whose new default leaves an overlaid charter too little room
  stops the start, naming the charter.
- **A restored charter is checked as a configured one** (2026-11-24,
  `../../draft/bounded-waits.md`, 7). A stored charter,
  current or overlaid, whose fixed part no longer fits its allowance (4.3)
  stops the start before any run meets it, rather than refusing its runs
  at their start (3). Its way out is a refused rendered room's: a
  configuration whose allowance holds it, or the previous build, starts,
  and the charter is changed through an entrance. Stored templates and the
  other stored settings are judged at their restore against their own
  bounds (`../root.md`, 9), so a charter's fixed part was the one stored
  value whose room the start left unchecked.
- **Reset.** A charter reset is judged against the catalogue and limits
  it will use, just as a charter set is. Accepting a proposal that resets
  a charter also checks room, including a proposal to restore a revision.
- **What isn't checked again.** Other stored proposals carry values
  checked at an earlier entrance.
- **A refusal.** A party's direct change or proposal is refused as a
  judged charter item, naming its item index; a run's proposal receives a
  host error with the refusal's words and its run continues. On restart, a
  stored current charter that fails either check ends startup with
  `temper-box serve: restart refused: ` and that check's words (4.5): the
  rendered room's (2026-11-04), or the fixed part's, naming the charter,
  its wake, its figure and its allowance.

### 4.2 The rendered room

On each wake the fixed part's check judges (4.3), temper sums the
charter's offered tools, its instructions with the parts that wake
selects joined to them, and the fixed parts, its alternative-model offer
line naming the alternative models of the charter that wake judges
(4.3): its phase's order but the first, then its sub-agents list, the
order's first being the run's main, which smith's line names as such,
and refuses one that leaves
its brief less than 2,048 bytes on some wake, naming the charter, the
wake and both figures (`../../protocol/configuration/limits.md`), the
first wake before the later where both do.
The bound is the engine's size profile's, the one its workers are
configured from (51,717 in the small one, for a window of 177,523 tokens;
in `standard`, the room of luna's window, `charter.md`, 5). An engine
without that figure, with no local agent, skips this check. A run smith
refuses for its host part anyway is held with smith's reason, the bound
and the figure, never a bare "invalid".

### 4.3 The fixed part

A charter is refused where its fixed part, on some wake, passes the
allowance (2), in decoded ownership or in encoded bytes: the comparison
`fitted_charter` makes before it fits a brief (3), made at apply.

- **On each wake a run can have.** jig joins a charter's text and the
  parts whose `on` meets a run's reasons (jig's `domain/tasks/messages.md`,
  6), and a run's reasons are a set: `first` lasts through a kept park
  and a retry, so a first run carries `first` with whatever woke it or
  waited, and a later run any of the kinds that choose parts together.
  Only `first` and `nothing_awaited` never meet, the notice being issued
  after a park that leaves the task idle. A reason more never selects a
  part less, so the largest sets bound every other, and the check judges
  two wakes: the **first**, every reason but `nothing_awaited`, and the
  **later**, every reason but `first`. On each, the instructions a run
  woken so reads: the charter's text, then each part whose `on` meets
  it, each joined by a blank line. So a charter's parts are summed but
  where no run reads them together: a part for `first` alone and one
  for `nothing_awaited` alone are judged apart. A charter that resumes
  is judged with its parts too, as a standing session reads them; a
  charter with no parts reads the same on both. This is the requester's
  rule (2026-11-30): a check that passes never lets a run be refused at
  its start for its fixed part. Judging each reason alone, as before,
  passed charters a run joining reasons could not carry.
- **Each wake's models** (`../../draft/archive/charter-models.md`, 11): a wake is
  judged on the phase a run woken so takes (jig's
  `domain/tasks/models.md`, 6), the first wake on the first phase, the
  later wake on the later phase where the charter has a `later` and its
  runs don't resume, else on the first. The charter judged on a wake
  carries that phase's named part as a run's charter carries models: its
  main model the phase's order's first, and as its alternative models
  the order's other records, then each record of the phase's sub-agents
  list where it has one, a model in both counted in each, since a run may
  carry it as its main and as a sub-agent. So a run of that phase, its
  main one of the order and its sub-agents its list or the order's
  others, carries no record the judged charter doesn't count, whether its
  charter or its task's choice gave them. A charter with no `subagents`
  and no `later` is judged on one set on both wakes, as before, and one
  that resumes on its first phase on both; a later order too large for
  the later wake is refused naming the later wake (4.5).
- **What it counts,** on that wake, beside those instructions:
  - the main model's name and effort, and each alternative model's
    name, effort and fixed cost, of the charter judged on that wake, the
    named part resolved (4.1);
  - where it takes the rest and grants sub-agents, `more`: smith's
    `more` holding the offer's fixed line and `read_models`' declaration
    (`tools.md`, 5), whether or not a run of it has a model beyond the
    named, so that it is an upper bound;
  - the declarations it is offered: the tools declared whatever its
    families, and those of each family its `tools` names, at the widest
    authority (`tools.md`); an asking charter's own tools and, where it
    names settings, `propose_settings`'s asking form;
  - the frame: the rest of smith's charter, at its largest: the largest
    Change contract and its delivery, the conventions and the reserved
    message's mark, whatever the charter.
- **A main from beyond the named.** A run whose main its task's choice,
  or the account its payer holds, takes from beyond its phase's named
  part, from the rest or from the other phase's lists alone (jig's
  `domain/hosts/charters.md`, 3; `domain/tasks/models.md`, 8), carries
  that main and the phase's named main among its alternatives: one
  model's record more than this check counts, and one more name in the
  offer. A sub-agent from beyond the named part reaches a run through
  `more` or is left out of it (jig's `domain/tasks/models.md`, 8), so it
  adds no record. Its brief's floor
  takes it: such a run's brief is cut by at most one LLM record at
  smith's codec bounds, far under the floor and the rendered room's
  2,048 bytes, and its start is never refused for it. Counting a main
  at those bounds for every charter with `rest` would cost each of them
  that record's room for a run few have, and counting the catalogue's
  widest would bring the catalogue back (`../../draft/model-offer.md`, 4).
- **jig's bound on a charter's encoded policy,** its host's charter room
  (`jig-domain-core-vocabulary`'s `charter_room::Room`), counts every
  list the charter names, both phases' orders and sub-agents lists,
  apart from either wake's: its widest model over each list's models and
  those it offers, and its named records those of every list, as it
  counted the order alone.
- **Without a local agent** the check runs, at the allowance of the
  smaller of `hub.charter_bytes` and 65,536 (2), rather than being
  skipped.
- **Its refusal** names the charter, the wake, the measure and both
  figures, and says what to trim (4.5). Where both wakes pass, it names
  the one whose fixed part is largest in the measure that failed, the
  first among equals; ownership is checked first.
- **The brief's floor:** a fixed part that fits its allowance but leaves
  the brief less than its floor, on some wake and in either measure, is
  refused the same way (`../../draft/archive/tools-by-role.md`, 6). The floor is
  what a goal's brief fills: its task, transcript tail, dependencies,
  attempts, plan and notes, each at its budget in the engine's profile
  (jig's `CoreBriefBudgets`), 13,312 bytes of body in the shipped
  profiles, whose standard profile takes the small one's budgets, with
  those six sections' titles, ownership and framing counted beside them.
  The allowance is checked first, then the floor, each in ownership first.
  A fixed part within its floor leaves a run whatever brief is left, and
  its brief is cut as section 2 says.

### 4.4 The costs, as facts

The declarations live in `temper-engine-smith`, which depends on
`temper-engine-domain`, so the domain can't measure them itself
(`skein/docs/foundation/programming-model.md`, 4). The
service layer, which holds both, measures them at startup with
`temper-engine-smith`'s `room::host_part` and gives the domain one table,
`temper-engine-domain`'s `room::HostPart`: each cost in smith's three
measures, and both bounds.

```rust
/// One cost in smith's three measures.
pub struct Cost {
    /// In smith's rendered host part, against `HostPart::bound`.
    pub rendered: u64,
    /// In the charter's decoded ownership (`Charter::owned_bytes`), against `allowance`.
    pub owned: u64,
    /// In the encoded charter (`encode_charter`'s bytes), against `allowance`.
    pub encoded: u64,
}

pub struct HostPart {
    /// Smith's host part in the receiving profile; none without a local agent.
    pub bound: Option<u64>,
    /// The charter allowance (2).
    pub allowance: u64,
    /// Rendered: smith's own text and the largest finish and deliver schemas.
    /// Owned and encoded: the frame (4.3), its main model's name and effort empty.
    pub fixed: Cost,
    /// One alternative model beyond its name's and effort's bytes.
    pub model: Cost,
    /// Smith's `more` holding the offer's fixed line, with `read_models`'
    /// declaration: paid where the charter takes the rest and grants sub-agents.
    pub more: Cost,
    /// Declarations offered whatever the charter's families.
    pub always: Cost,
    /// Each family's own declarations, in `ToolFamilies::JIG`'s bit order,
    /// delegate first and ask last.
    pub families: [Cost; 12],
    /// An asking charter's own declarations, and `propose_settings`'s asking form.
    pub asking: Cost,
    pub asking_settings: Cost,
    /// Smith's families, rendered, paid where the policy turns them on.
    pub inspect: u64,
    pub modify: u64,
    pub shell: u64,
    pub agents: u64,
    /// The brief's floor (4.3): its six sections at their budgets, owned and
    /// encoded, with their titles and framing; rendered zero.
    pub floor: Cost,
}
```

- **The costs add.** A charter's fixed part in each measure is `fixed`,
  plus its instructions' bytes on the wake, plus its main model's name and
  effort, plus each alternative model's `model` and its name and effort,
  its models those of the charter judged on the wake (4.3), plus `more`
  where it takes the rest and grants sub-agents,
  plus `always` and the cost of each family its `tools` names, or, for an
  asking charter, `asking` and, with settings, `asking_settings`. The
  rendered room's sum keeps its own rules (4.2): the wake's parts joined,
  smith's closing blank line and the alternative-model offer's words,
  `more`'s line among them where it is paid. No figure of the table
  reads the catalogue's other models.
- **The offer fills the slots** (`declarations.md`, 1): `always` holds
  `read_docs` alone, the one tool declared to a charter that isn't asking
  whatever its families; each family's slot holds its tools at the widest
  authority, the delegate family's `change` in its plan form; the asking
  slots hold an asking charter's own.
- **What the domain can't read is taken at its largest.** A model's
  encoded cost includes its endpoint's name, which the domain doesn't read:
  `fixed` and `model` are measured at the longest name of the encoding's
  endpoint table, so the sum is never under smith's measure. Likewise a
  model's optional fields (its account, its effort, its price's cache
  write) frame its encoding only where present: `fixed` (its main model)
  and `model` are measured with each present, an effort empty, so the
  encoded sum overstates a model lacking one by that field's framing, a
  few bytes, and is never under.
- **Held to smith's measure** by `temper-engine-smith`'s step tests, as
  the rendered table is today: for each stock charter on each wake, the
  charter judged on that wake (4.3), under a Change contract, its models
  on the longest endpoint name, the sum equals `owned_bytes`; with each model's optional fields present (an
  absent effort empty) it equals the encoded length of
  `temper_engine_smith::charter`'s charter without its brief, and with the
  stock's own models it is at or above that length.
- **Without a local agent** the service still measures the owned and
  encoded costs, which need no agent's limits; `bound` is none, the
  rendered costs are zero, and the rendered check is skipped (4.2).
- **The floor is measured as the declarations are:** the service builds,
  in smith's encoding, a brief of the six sections at their budgets from
  the engine's profile and measures what it adds to a charter in each
  measure; the domain adds `floor` to a fixed part where it judges the
  floor (4.3).

### 4.5 The refusals' words

- **The rendered room:** `charter N on a W wake leaves its brief R bytes
  of its host part's B; it needs at least 2,048`, with thousands' commas
  in the figures and room zero when the non-brief part consumes the
  bound: `charter 5 on a first wake leaves its brief 998 bytes of its
  host part's 5,001; it needs at least 2,048`.
- **The fixed part past its allowance:** `charter N on a W wake is F bytes
  M before its brief, past its allowance of A; trim its text, parts or
  tool families`, where
  `W` is the wake, `first` or `later` (4.3), and `M` is `owned` or `encoded`, with thousands'
  commas in the figures: `charter 5 on a first wake is 66,012 bytes owned
  before its brief, past its allowance of 65,536; trim its text, parts or
  tool families`.
- **The fixed part within its allowance but short of the floor:** `charter
  N on a W wake is F bytes M before its brief, leaving its brief L of the
  B its floor needs; trim its text, parts or tool families`, `L` the
  allowance less `F` and `B` the floor in that measure: `charter 5 on a
  first wake is 54,320 bytes owned before its brief, leaving its brief
  11,216 of the 13,880 its floor needs; trim its text, parts or tool
  families`. The refusal (`temper-engine-domain`'s `room::Unfit`) carries
  the floor's figure beside the allowance, zero where the allowance itself
  was passed, and its words follow from which was.

### 4.6 The room a project's words get

The deployment's charters the root gives the forge
(`../../protocol/temper-dir.md`, 8.1) carry, for each named charter, the
room it leaves a project's charter run by its settings, by this
section's measure, so that a project's file that passes is a charter
every run of it can carry:

- **The charter as its runs carry it:** the newest charter by that name,
  its named part resolved (4.1), each wake judged on its phase's models
  (4.3), so the room it leaves a project's words
  is the same whatever the deployment's catalogue holds, with its
  overlay's words in place of its own, since a
  bound run reads the project's words, then the overlay's
  (jig's `domain/engine/project-charters.md`, 5).
- **On each wake 4.3 judges,** the most bytes the project's words on that
  wake may take: its instructions and each of its parts whose `on`
  meets the wake, joined as jig joins them, a blank line before each part
  and between its instructions and the overlay's. The room is what keeps
  that charter's fixed part on the wake within its allowance and its
  floor (4.3), in owned and in encoded bytes, and, where the rendered
  check runs, its host part's 2,048 bytes for the brief (4.2): the
  smallest of the three, beside the measure that sets it, owned before
  encoded before rendered among equals. A word's byte counts one in each
  measure; what an encoding adds as the words grow is reserved at its
  largest, so a file within the room is within the fit.
- **Whole,** jig's bounds on a bound charter (jig's
  `domain/engine/project-charters.md`, 6), which count every part
  whatever wakes select it: the most bytes all the project's words may
  take, each part priced as jig prices one, within `core.run_bytes`,
  and the most parts, within `tasks.charter_parts`, the overlay's
  counted.
- **None where nothing fits:** a wake on which the charter with no
  project words already fails has no room, and the whole none where the
  overlay alone passes jig's bounds; a file run by that charter then
  fails whatever it holds.

## 5. Open questions

- **A charter where the process has no local agent.** The engine does not
  know its remote worker's charter allowance, so it fits a charter to the
  smaller of `hub.charter_bytes` and smith's 65,536 (2), and a remote
  worker that takes more, the reference's 127,480 among them, receives its
  brief cut at 65,536. The worker's hello on jig's link, which names its
  reply bound (`tools.md`), could carry the allowance beside it, or the
  engine's document could name it in `hosts.workers`, and the request
  `landing-behind-main` of 2026-11-08 asks it be sized as that bound is.
  Default: the smaller of the two defaults.
- **Wakes narrower than jig's sets.** The check judges the largest sets
  of reasons jig lets a run carry (4.3). A charter whose runs never in
  fact join some reasons still pays for their parts together; jig names
  no narrower set per charter, so none is judged. Default: the two
  largest sets.
