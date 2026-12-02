# What a client can read

Draft, 2026-12-02, from an incident handoff the user brought that day.
A pending settings proposal that a client couldn't read took down every
page on dev.fabrig.ai, not just its own card, and kept them down until
someone rejected it by hand. This draft fixes that one bound, the class
of bounds like it, and the rule that let one unreadable record take the
whole stream with it.

## 1. In one page

- **What happened.** On 2026-12-02, after dev.fabrig.ai moved to 0.0.23,
  a chat proposed a settings change whose charter named 32 model
  alternatives. The engine admitted it, as its profiles allow 63
  (`jig/crates/jig-protocol-config/src/profile/standard.rs`), and put the
  pending proposal in project 2's Needs you. From then on, the Work page
  drew its rail and landing summary, then cycled Live and Offline with
  everything else blank. The native client did the same from its launch
  screen, at the old build and at the deployed one. Rejecting the
  proposal through `temper ctl` brought every client back. The engine
  never stopped.
- **Two faults, one on top of the other.**
  - *A bound below what the engine sends.* The client narrows
    `Charter.alternatives` (and `Overlay.alternatives`) to its `rows`
    knob, the number of entries in a page's short lists, which temper's
    terminal and web shells set to 16
    (`jig/crates/jig-client-protocol-link/src/limits.rs`, its `wire`).
    The wire carries 63 (`jig/crates/jig-client-protocol-wire/schema/client-v45.schema`,
    record `Charter`). So the inbox needs row, 7,826 bytes and well
    inside every byte bound, was refused for its count. The narrowing is
    older than the redeploy: no charter had named more than 16 before.
  - *One record takes the whole stream.* A record refused for a bound
    drops the shared stream, which opens again after its backoff
    (`jig/docs/design/protocol/client/versions.md`, 1, *A record the
    client can't read*; `jig/crates/jig-client-protocol-link/src/component.rs`,
    its `streamed`). The engine then sends the same record again, so the
    stream drops again, for good. Every watch on the stream goes with
    it, so every page goes blank, not only the part that held the
    record.
- **The fix, in three parts.** The alternatives keep the wire's ceiling
  (2). The same mismatch is a class: a survey found 25 more fields a
  client narrows below what the engine admits, some met in ordinary use,
  as a tool call's input over 512 bytes. Each is fixed the same way, with
  a check that keeps the class from coming back (3). And a record refused for a bound, once its
  frame is read, stays its watch's problem: the stream and every other
  watch stay live, and the page part says what it couldn't show (4).

## 2. Charter alternatives keep the wire's ceiling

- **Out of the `rows` class.** `Charter.alternatives` and
  `Overlay.alternatives` leave the members `wire` narrows by `rows`, and
  keep their ceiling, 63, which is what the engine's profiles admit
  (`jig/crates/jig-protocol-config/src/profile/standard.rs` and
  `jig/testing/jig-protocol-config-fixtures/src/small.rs`, both 63). A
  charter's alternatives are the engine's to bound, by its settings'
  `alternatives`, not a page's to choose. No new client knob: the
  wire's ceiling already says the most any engine sends.
- **The rest stays.** The document byte bound, the schema and its
  layout don't change, so nothing on the wire moves, no layout is
  converted, and no client or engine needs the other upgraded first.
  The schema's header comment that says Charter.alternatives is
  "capped at 16" is corrected: comments are in no layout
  (`skein/docs/design/data/codec/layouts.md`, 2).
- **Every reader takes the wider count.** Each path that reads a
  `Charter` or an `Overlay` reads up to 63: the inbox's needs row, the
  proposal's review, the settings page, a charter's history and the
  client's small store. A view that sizes its list of alternatives from
  `rows` sizes it from the new bound.
- **Tested,** in focused: a real settings proposal whose charter names
  32 alternatives, put in a project's Needs you, read by a client at
  temper's shell limits (`rows` 16). Its card draws, Work finishes
  loading, the stream stays live, and the proposal's review shows all
  32. One at 63 reads the same.

## 3. Every bound a client narrows covers what the engine admits

- **The rule.** A client may narrow a receiving bound below the wire's
  ceiling only for what it asks for itself, as the rows of a window it
  opens, since the engine sends no more than asked. Anything else the
  engine stores and sends (a person's input, an agent's, the
  deployment's configuration, a list that grows over time), the client
  reads up to what the engine admits, under every profile the
  application ships. A client that shows less than it reads cuts what
  it shows, in its view, and never refuses the record for it.
- **Found by a survey** ([client-bounds.notes.md](client-bounds.notes.md), 1):
  25 fields beside the alternatives at the terminal and web shells'
  limits, five more in the web shell's small-window mode. The likeliest
  in ordinary use: a live tool call's input past the shells' 512-byte
  `text` (`CurrentCall.input`, `WritingCall.input`), which drops the
  stream for as long as the call runs; a task's text read in chunks past
  512 bytes; and a refusal naming more tasks than `rows`. Each is first
  reproduced by a focused test at temper's shell limits, then fixed as
  in 2: the client reads up to what the engine admits, or the wire's
  ceiling. One the test can't reproduce is recorded in the notes and left.
  The schema header comments the survey found stale are corrected with
  them.
- **Kept by a check.** A focused test in temper's client tests compares each
  bound the client's `wire` and `receiving` narrow with the engine's
  admission bound for the same quantity, under each profile the
  application ships, and each of temper's shells, and fails naming the
  field and both values. A new
  narrowing has to name the engine bound it is below, or that it is a
  window's rows.

## 4. A record too large stays with its watch

- **Today** (`jig/docs/design/protocol/client/versions.md`, 1;
  `jig/docs/design/client/domain/client/watches.md`, 2): a record refused
  for a bound or out of its order drops the stream, which opens again
  after its backoff, the link offline meanwhile.
- **Now: a delivery whose frame reads is its watch's alone.** When the
  stream's record reads, its watch named, and only the document or the
  run's text it carries is refused for a bound, the link keeps the
  stream:
  - *the watch's handles* keep the document they held, if any, and are
    told the watch's delivery was too large, with the watch's subject
    kind, the field the decoder refused (the path it already names as
    it reads, as `Charter.alternatives`, which the link today drops as it
    classifies the problem) and the bound;
  - *the watch stays open,* and the client keeps the digest it refused.
    The engine sends no delivery equal to the one the client last took
    (`jig/docs/design/client/domain/contract/watches.md`, 1.2), so the
    same record isn't sent again on this stream, and the next delivery, with
    another digest, is read afresh: the part heals by itself when its
    subject changes, as when the proposal is decided. A reopened stream
    reopens the watch naming the digest it holds, so the engine may
    send the refused record once more, and it is refused once more, by
    the watch alone;
  - *every other watch, and the link,* stay live, untouched.
- **A run's text too.** A run's text comes inline in its stream record,
  not as a piece read later as a delivery's document is, so its body
  past a bound refuses the whole record today. The link reads the
  record's kind and watch before its body, and a body past a bound is
  its watch's, as above. Nothing in the layout moves.
- **The engine likewise.** A document or a run's text the engine can't
  make or encode within the wire's bounds ends that watch, saying why,
  where it ends the person's whole stream today
  (`jig/crates/jig-protocol-engine-clients/src/watches.rs`).
- **What still drops the stream:** a record whose frame can't be read
  (the stream event itself past a bound), a record out of its order,
  and anything refused on `me`'s own watch, which is the stream's. A
  record malformed or of another version still makes the link out of
  date, `unreadable`, as today.
- **The application says it.** Each temper page draws a watch whose
  delivery was too large as its part couldn't be shown, in its own
  place, with the subject, field and bound in its details. The rest of
  the page draws as usual.
- **Tested,** in focused: a fake engine delivers the same oversized
  document on one watch again and again, within one stream and across
  reopened ones. The stream stays live, a sibling watch keeps
  delivering, the watch's handles are told once per digest, and no
  backoff starts. A later delivery under the bound heals the watch. A
  frame past its bound still drops the stream.

## 5. Out

- Dropping one oversized row and drawing the rest of its page (6).
- The other seams where the survey found one unreadable item taking
  more than itself (notes, 2): a batch reply whose one bad member loses
  its siblings, the worker's and the agent's channels, a stored row that
  stops the store or the engine's start, temper's stored rows, and the
  client's small store at launch. None is a client's bound; each is a
  draft of its own if the user wants it (6).
- Telling the engine or the factory that a client refused a record:
  the client says it to its person alone.
- Any change to framing, layout checks or the out-of-date rule for a
  record that is malformed or of another version.

## 6. Open questions

- **Row by row.** An inbox page's rows are length-prefixed pieces, so
  one row past a bound could be refused alone, its page drawn without
  it. Default: the watch is the unit for now (4), and a row is later.
- **`me` past a bound.** `me`'s watch is the stream's own, so a `me`
  refused for a bound still drops the stream and meets it again. The
  engine bounds `me` itself, so this needs an engine past its own
  bounds. Default: leave it; the survey found no way to it.
- **The other seams** (5). Which, if any, to draft next. Default: none
  until the user picks; the store's is the most severe, since one
  unreadable stored row stops the store, and at a restart the engine's
  start.
