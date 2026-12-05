# documents: status

2026-12-05. Where the tree's code lags or departs from [documents.md](documents.md).

- **Not yet:** 7: an ended job whose ending carries its result, a done one, reads as unknown by its number and is left out of its requester's ended delegates: the vocabulary's `result_value` (`jig-domain-core-vocabulary/src/documents/task_tree.rs`) refuses a job's result rather than giving it as a report with no words [in flight: change 34154].

- **Design departs:** 1, *Its waits*: a client at the layout before the `deferral` member doesn't show the wait without it, where `temper/docs/design/draft/deferred-questions.md`, 8 has "an older client shows the wait without it": clients are not bridged, so it is refused at its hello and reloads (`../../../protocol/client/versions.md`, 1 and 2). The member's default reads a record kept at that layout as the wait without it, and ctl's JSON leaves the key out where a wait has none (temper's `client/ctl/results.md`, 2), so a script reads such a wait's JSON as before. Why: bridging clients is the protocol's Later, and every layout change costs a client a reload alike. The goal's design, 2026-11-30.

- **Not yet:** 1: the omitted-count mark gap remains `../../../domain/engine/settings-catalogue.status.md`, 2.

`reads.md`, section 1, and `watches.md`, section 1.3 have a party's scope and withheld turns by plan
`ui-ask-m4` but for the gaps below: `NoteScope::Party { party }` on the
contract, the client wire's v21 and the clients' cursor; a party's scope
read, corrected and deleted, naming project 0, by that party alone, any
other party's read unknown and their edit or deletion refused as
unknown, an owner's included, but for one naming their own scope and
another's entry (`../../../domain/engine/briefs.status.md`, 2.1); a turn read, and activity's pages, to a
party other than the task's requester carrying the turn's bytes as
`jig_protocol_transcript::withhold` projects them by the component's
`Settings.private`; and a private tool's live call sent with its input to
the requester alone and with its tool alone to every other follower. The
client protocol world's
`party_notes::a_person_reads_corrects_and_deletes_preferences_through_the_client`
and `turn_read::a_turns_private_parts_reach_its_person_alone_over_the_wire`,
and the core world's `withheld.rs`, hold it.

- **Not yet:** 3: the withheld-turn read failure remains `reads.status.md`, 1.

- **Departs:** 1: an omitted template's preview and its new task's next-run
  model can differ while no supporting worker is ready. `Core::preview_llm`
  (`jig-domain-core/src/runs/llm.rs`) takes the first of `Core::offer`, which
  needs no host for a direct source; `task_llm` uses `model_readiness`, which
  needs a host even for that source, then falls back to the first serving
  account. With a Claude program account and an OpenAI direct account, no
  ready worker leaves Sol in the preview and Opus in the task document.
  The plan deliberately kept direct sources offered across worker restarts
  and left the run's readiness check unchanged; that does not establish
  the promised agreement. Seen by reading; no runtime result is supplied.

- **Not yet:** 1: `me` gives `words_bytes` from `people.words` for a party's
  spec, message and answer, but says no bound on an amendment's: the long-words
  plan carries the words bound alone.
- **Not yet:** 3: `me` represents a refused creating offer by absence,
  without carrying its refusal reason, including an authority-limit
  refusal when an executor list exceeds `documents.lines`.
- **Not yet:**  the missing task acts remain `requests.status.md`, 2. 1: the accounts document's aggregate `settled` counts only the party's pending sign-ins, not the program checks they asked, and lists no host whose answer is pending (`jig/crates/jig-domain-core/src/documents/accounts.rs`). 3: creating's executors list charters and procedures, not persons or roles (`CreateBounds`); the result UTF-8 check remains `requests.status.md`, 2; the project-removal offer remains `requests.status.md`, 2. 6: the `holds{project}` read.  the transcript-horizon read remains `reads.status.md`, 1.  application streams remain `watches.status.md`, 1.4.

`README.md`, section 2's browser-approved sign-in is present on the client wire and
in the clients' component. Only a take with the secret makes the ordinary
sign-in of the browser's party; a bearer's decision is refused.
