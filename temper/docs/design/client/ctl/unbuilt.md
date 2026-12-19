# ctl: unbuilt

What was asked of `temper ctl` and isn't built, and the questions left
for the user, from the area's old documents and status files and the
drafts `client-bounds` and `external-agents`.

## Tools

- From tools.md: the group `qa`, with `qa marks`, `qa passes` and `qa choose`.
- From tools-reads.md: the reads `repository receipts`, `hold list` and `landing times`.
- From areas.md (area 3): `deployment show`, and the project's own `policy` and `pool` operations beyond `project role` and `project fund`.
- From areas.md (area 3) and tools-acts.md: `task move TASK REASON`, `task move --under`, `task succeed --by`, `task hold` and `project hold`.
- From areas.md (area 2): a procedure executor chosen when starting a goal, and a `seen` act.
- From areas.md (area 4): jig's plumbing whole: `create`, `propose` and `compound --project PROJECT FILE`, a batch, a proposal or a compound request given as JSON, keyed.
- From areas.md (area 6): `forge forget`, which sends no request on the wire.
- From command-line.md: `temper ctl DIRECTORY GROUP VERB --help` printing the row as `temper ctl help GROUP VERB` does; ctl parses a leading `help` alone.
- From README.md: a tool to remove a service, once jig builds the act.
- From areas-forges.md: the forge's read family's tools beside `forge list`, as the engine serves each of the forge's other parts.
- From areas-accounts.md: model catalogue changes (catalogue settings, adding a model by name, refreshing an account's list); `model list` only reads the offer.
- From areas-accounts.md: `account import` patching an older moved form (jig's form patches, then skein's record patches) once a form 2 exists.

## Words and results

- From areas.md: `temper help task`'s Limits still says ctl cannot take a task or hand it back, though `task take` and `task hand-back` do so for a person task.
- From results.md: a task wait refused by a worker's hello prints its stop bound as `allowed grace N ns`, not whole seconds.
- From results.md: a watch refused because the core is not ready, with its own deadline line; jig has no not-ready watch refusal, so the client may say all watches are in use.
- From tools-reads.md: `settings show charter NUMBER --project PROJECT` does not say whether the text is the stock's or was set whole when no project charter binds it and its newest setting has no overlay.
- From tools-acts.md: the engine host's read of a settings file returns no notices.
- From areas-goals.md: a refused creating offer cannot tell its capacity cause from its role cause, since jig's `me` carries absence alone.
- From areas-goals.md: a budget raised by `task amend` is charged to the task's existing funder, not to the party who gives it.
- From areas-accounts.md: a key's add or replace and a sign-in's start or finish keep generic not-offered words; distinct reasons need jig's account refusals to distinguish their causes.
- From README.md: a replaced task proposal's decision answered `decided first:`, which needs jig to retain the decision and name its decider.
- From README.md: a failed-run hold's failure text; the log directions keep no text with the task.
- From README.md: a person task's refusal past its contract carrying its bound, which changes a stored form and jig's protocol.
- From README.md: who answered a closing person task with no holder; jig's live document does not say.
- From tools-acts.md: an effort refusal naming the effort for a model absent from `me`; jig's refusal carries no effort.
- From tools-waiting.md: a busy watch's precise cause (watch capacity or an opening's load slot); jig's refusal does not distinguish them.
- From command-line.md: the core's reason at the client's deadline, beyond not ready, carried through jig's wire and link.

## MCP and outside agents

- From the external-agents draft and mcp.md: the engine's `/mcp` over MCP's Streamable HTTP, with no session, each POST one call, and MCP's authorization for it (protected resource metadata, tokens bound to the endpoint and mapped to parties, client metadata documents, a consent page for programs).
- From mcp.md: progress notifications for a long wait, should a program's idle limit come under `--wait-most`.
- From README.md and tools-crates.md: `temper-client-tools-jig` extracted into jig's tree as `jig-client-tools` when a second application wants the tools; it still names `temper-settings-form`.
- From tools-crates.md: more of the tools' tests moved down into jig's part, with a harness of the runner and jig's rows alone.

## Tests

- From testing.md: the long-chat wait with a fake model refusing its resume, concurrent reads and a same-key retry, its outcome captured at both sides.
- From testing.md: joined stories of a model's amendment, `playground end`, `forge remove`, and a set up or a connect without FORGE; a joint component correlating forge setting reads, historical revisions included.
- From testing.md: the one-process world's connected Forgejo, its tokens connect, a replace of its git token and another user's tokens stopped.
- From bounds.md: the browser's membership boundary, a third membership and the nine-membership bound checked through the browser.
- From command-line.md: the cause of a long-chat wait and of the reported settings silence, captured with the engine's answer and the client's pending state together.

## Questions

- Question: from the external-agents draft and mcp.md: when the engine's `/mcp` comes. Recommended: once the local server has been used by an agent outside temper.
- Question: from the external-agents draft and mcp.md: authorization flows for an agent with no shell. Default: the person runs them; a flow handing the model an address to give the person is designed apart, if wanted.
- Question: from the client-bounds draft: refusing one inbox row past a bound alone and drawing its page without it. Default: the watch is the unit.
- Question: from the client-bounds draft: a `me` past a bound still drops the stream. Default: leave it; the engine bounds `me` itself.
- Question: from the client-bounds draft: which other seam where one unreadable item takes more than itself to draft next (a batch reply, the worker's and agent's channels, a stored row, the client's small store). Default: none until the user picks.
- Question: from README.md: the one-shot host's place. Default: it moves into `jig-client-shell-native` with the extraction, if jig wants one.
- Question: from README.md: whether `task show` says an amendment set a task's instructions. Default: printed as they are, a word for their source once jig's document says it.
- Question: from README.md: a milestone's phase in `task activity`. Default: `phase changed`; a `history` tool if an agent needs one.
- Question: from README.md: raw values left in the text (a role's number, a grant's connector, kind and pattern, an amendment's implications, a turn's references, `me`'s account lines, charter and procedure numbers, authority walls in nanoseconds, another connector's change contract, a choice as `option N`). Default: as printed until words reach them.
- Question: from README.md: whether `temper-box open` at a stopped box says at once that nothing listens, as ctl does.
- Question: from README.md: for an account with no source for this work, whether the wait names what it lacks and `waiting on:` prints `an account`. Default: as printed until QA meets one.
- Question: from README.md: the bounded-act line for acts other than `task amend`, and its person form. Settled when jig bounds another act.
- Question: from areas-accounts.md: naming a source in `--source SOURCE`. Default: by kind, by a program source's name once an account may hold two of a kind.
- Question: from areas-accounts.md: an export's `written` answered to a later call. Default: as now; the alternative keeps FILE's path with the kept request, a stored format.
- Question: from areas-accounts.md: why a moved record is "not ours". Default: `account import`'s own form check; a reason on jig's refusal is jig's, when a form 2 exists.
- Question: from areas-forges.md: protection on a forge temper owns. Default: the bot stays a writer until a person on an owned forge sets a rule temper should know.
- Question: from areas-forges.md: a tokens file's layout. Default: `NAME VALUE` lines; JSON or a file per token if an agent needs one.
- Question: from areas-forges.md: an agent and GitHub's browser steps. Default: ctl prints the link for a person and opens nothing.
- Question: from areas-forges.md: the picker's read as a keyed request. Default: kept as any keyed request, a read of the forge's family once the engine serves one.
- Question: from areas-forges.md: waiting on one forge. Default: `--until settled` or `connected:FORGE`; a watched `forge show FORGE` if an agent needs one.
- Question: from bounds.md: a turn's outcome past the client's text. Default: 32 KiB.
- Question: from command-line.md: a kept request the engine cannot decode retries until retention. Distinguishing a terminal 400 from a lost answer is the protocol owner's decision.
- Question: from command-line.md: `temper-box open` and `temper ctl` on one DIRECTORY, neither supported nor detected. Default: the lock is ctl's alone until `temper-box open` takes it.
- Question: from findings.md: a goal's reds in one state, `--goal` with `--state`. Default: refused.
- Question: from milestones.md: the pages' state words and headline in `milestone show`. Default: facts and totals until the pages give one function both use.
- Question: from overlays.md: stacking a proposal's files. Default: `settings propose` takes one file.
- Question: from overlays.md: a proposal card's detail of an overlay's fields. Default: unchanged.
- Question: from tools-acts.md: the settings reference's `reserve_time` pointer naming `temper help settings`, with a check. Default: left to wording work.
- Question: from tools-acts.md: a step before a project goes public. Default: none; the words come with the answer.
- Question: from tools-reads.md: whole reads saying a cut first. Default: their end line alone.
- Question: from tools-waiting.md: `--until phase:` in the words `task show` prints. Default: the phase word, until the header and the condition share one spelling.
- Question: from ways.md: the pages' pass for picking a way, and a role's names beyond `owner`.
