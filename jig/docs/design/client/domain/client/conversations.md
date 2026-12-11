# Conversations

`jig_client::thread`, a helper (`helpers.md`): a conversation's thread,
for any presentation of a chat or of any agent task's activity.

## 1. The thread model

- **A model the application holds,** `Thread`: step code with limits of
  its own, fed what the client gives: the pages of the task's activity
  read (`README.md`, section 6), the task's document and its run's text from their
  handles (`watches.md`, 1 and 3), and the task's pending `Message`s with their
  answers (`requests.md`), each alone or at its place in a compound
  request, whose answer numbers its words by that place (../contract/requests.md,
  4). It merges, in order, committed turns, the
  party's words, work summaries, proposals and provisional text, across
  windows and gaps. It sends nothing and reads nothing itself.
- **A committed line keeps its wall time** from the task's activity,
  including a turn that does not decode. A person's pending words have
  no committed time until their activity arrives.
- **A window kept and resumed.** An application that stops showing a
  conversation it may show again can take the thread's committed window
  out of it (`Thread::keep`). The kept window holds its lines and their
  edges, how far the thread has read and how far the task's document
  said the task committed, the newest model and usage (section 2), and
  the thread's own bounds and options. It never holds the thread's live
  turns, its pending words, its opened calls or its chips' watch, which
  belong to a conversation being shown. So nothing in a kept window is
  live, and it holds no handle. A read out when the window is taken is
  let go, with what it had staged. A thread resumed from a kept window
  (`Thread::resume`) holds the same lines, with no read out, and reads
  on as the thread it came from would. A kept window weighs its lines'
  weight (section 4), thinking included, and can be cut (section 4, *A
  kept window cut*), so that its keeper can bound what it keeps.

## 2. Committed activity and turns

- **Committed, read in pages from the end.** A task's activity is a list
  the engine keeps in the order it committed: the words parties wrote to
  it, each run's beginning and end, its turns, the results and news it
  heard, the decisions made about it (../contract/reads.md, section 1). The
  application reads it a page at a time, newest first, as it needs
  older lines.
- **Turns, decoded below the client's surface.** A turn is bytes of
  smith's vocabulary, which the engine never reads
  (`../../../domain/engine/executors-transcripts.md`, 1). `jig-client-protocol-link` decodes it
  with `jig-protocol-transcript` into the client's own turn: its
  messages; their blocks of text, calls and results, each call named by
  its tool with its input as written and its outcome summarised; what
  it used and spent; and `llm`, the model its completion was made with and
  the effort it asked for, as the turn names them (smith's
  `protocol/transcript.md`, section 2), none where it names no model. A
  call to the engine carries, as its objects and
  parts, what the core wrote beside the turn under its name
  (`../../../domain/engine/executors-transcripts.md`, 1), never what its answer's words say.
  A call's outcome is its result's first line with words, within a
  field's `text`; its result block keeps the summary whole. The committed
  turn shares one `turn_text` budget, priced in `README.md`, section 11's order, so its
  calls' names go last; `llm` stands outside that budget, as its usage
  does, and is never cut. A text cut at the bound ends in "…", where it was
  cut, and the decoded turn is marked. A turn read alone (`Read::Turn`,
  an archived turn) is decoded whole instead: its texts within twice the
  bytes it was carried in, since each text is within them once and an
  outcome repeats at most its result's first line, and its messages and
  blocks within smith's transcript ceilings, so nothing of a turn the
  archive's byte bound admits is cut, a call's input included, and a
  reader paging it reads every byte; one past that bound is too large,
  as now (`README.md`, section 11).
  A turn read alone includes an opening's retained system text as a leading
  system message, including the supplied instructions and fitted brief.
  Activity pages keep conversation blocks alone, so inspection metadata
  consumes no conversation window or words budget. Brief-tail rendering
  excludes archived system context: a fresh run composes its own prefix.
  The archived message bound reserves one more than smith's message
  ceiling for that system message. Version-6 turns remain readable with
  their system context unavailable, never rebuilt from task settings.
  Neither the application nor the helpers link smith.
- **Withheld archive copies.** A withheld activity turn and a named
  withheld turn use the same archive encoder. Before encoding, remove
  readable reasoning summaries from replay, keeping the other native
  fields and the positions of the turn's blocks. If a replay envelope
  cannot be read or scrubbed, drop the envelope, never pass it through.
  This is in addition to the turn's existing private brief and tool
  projection. A summary can repeat a private result from an earlier
  turn, so the rule does not depend on which private blocks this turn
  contains. Withholding never changes the stored turn.
- **An opt-in display summary.** Only the Tasks transcript, the
  `temper ctl task activity --json` read and a terminal's conversation,
  temper's TUI's chat and talk, which shows it as its person chooses,
  opt in, including their continued
  activity pages. The link keeps the selection on the local read; the
  client wire is unchanged. The projection gathers a turn's readable
  Responses summary entries in replay order and gives them one thinking
  block before the turn's assistant content. No archived turn view,
  the browser's Chat, brief, `see`, or agent answer opts in. Do not count this block in
  the source-to-projected passes: finish the ordinary projection first
  and admit the extra block from spare display room. Taking it away does
  not alter the other blocks, their call pairing, or the turn's cut flag.
  An unreadable envelope or summary gives no display text, not a bad turn.
  The engine fits the ordinary archive and page at the existing carrier
  and reply bounds before keeping any extra encoded summary bytes. It
  keeps the same ordered rows and cursor when those lists are cleared.
  The client fits the ordinary turn before the optional display block;
  the opaque block's ordinary size does not count the display list.
- **What the conversation last ran on.** `Thread.latest_llm` is the `llm`
  of the newest decoded turn that names a model, taken when the window
  reaches the end where live rows are added; reading older pages leaves it
  as it is. An undecodable turn or one naming no model is passed over;
  with no named model in that window the held value stays. It says what
  that completion used, whatever its run was given, and is none until a
  turn naming a model is read. A run that committed no turn supplies no
  new value; this is not proof of what the latest run used (`README.md`, section 15).
  `Thread::latest_usage` likewise keeps the usage of the newest decoded
  ordinary turn read at the live end, including zero counts, paired with
  its optional `Thread::latest_context_reference`. The decoder keeps the turn kind: a window turn's usage describes
  compaction and is not taken for this figure. Reading back does not
  replace or discard the value.
  `Thread::caught_up` says the thread has read as far as the task's
  document announces, so that a page can tell "none yet" from "none".
- **A job is a call's outcome,** worded like any other call's. A call
  that answered `running` reads "started as job N", never "is running":
  a job ends with its activation (smith's `protocol/transcript.md`,
  section 4). A `job` call names its job by number and what it
  answered. `JobsFull` and `UnknownJob` read as invalid calls. A call
  not run reads with its why: stopped, outside the choice, or after a
  failed write. The turn's count of jobs is not shown.
- **A call's answer kind,** beside its outcome and its failed flag: the
  word smith's shapes vocabulary gives its stored result
  (`smith/docs/design/shapes.md`, 3), by what came of the call, done,
  refused by the tools, invalid or not run by the session, as smith's
  worlds class the same result; `delegated` for a text its host
  answered, whose failed flag stays all the turn says of how it went;
  none where the turn holds no result for the call. `jig-protocol-transcript`
  classes the stored result as it decodes the turn; the wire carries the
  turn's bytes as before. The word stands outside the `turn_text`
  budget, as `llm` does, and is never cut. A live call (section 3)
  carries none: its record on the client wire is as it was, and no
  version moves.
- **A turn that does not decode** reaches the application as such, with
  why: another version of smith's transcript (naming the one found),
  malformed, or past the client's bounds (`../../../protocol/client/wire.md`,
  section 1). It is a line of the thread, never dropped, and no other
  turn is read in its place.

## 3. Live activity and pending words

- **Live, then committed.** While a run is live, its text is the
  thread's provisional line, kept under the turn's name until the
  committed turn of the same attempt and number takes its place: the
  thread keeps a line per turn, since the client holds only the turn
  being written (`watches.md`, 3). Past the thread's `lines` or `bytes`,
  the oldest provisional lines go. A line keeps its text's start, up to the thread's
  `live` bound. Within the same retry, suffix snapshots extend that prefix
  only where their bytes meet or overlap it; a gap leaves the prefix in
  place, marked cut, never joined across missing bytes. Its retained start
  and the newest stream offset are separate. A snapshot from the full
  origin, a newer retry or a new attempt replaces it; otherwise it only
  grows, and past the bound stays as it is until its committed turn takes
  its place. A run's end takes no line away by
  itself, since its committed turn may be a read away and a person may be
  reading those words: once the run has ended and the committed activity has
  been read, a line no committed turn replaced goes. That is a turn lost with
  its host, which never commits, and the next run starts after the last
  committed turn.
- **A person's words, in three states:** being sent, while their
  `Message` is pending; sent, once its answer names their message in
  the task's inbox; read, once a committed turn says it read through
  that message. Before taking more words, the thread frees room held by
  words a committed turn has read. `sending` refuses a send past `lines`,
  `bytes` or the per-message `text`; the composer keeps the draft and says
  it was not sent.

## 4. Window bounds and paging

- **A window bounded by size.** A thread's `bytes` bound its lines: a
  line weighs its bytes of words, texts, names, inputs, outcomes and
  summaries, and `LINE_ROOM` (64) for itself and for each message, block,
  object and part it holds, so the bytes bound what lines make of a page as
  they do what lines hold. Its `lines` is a second bound for a presentation
  that prices its tree by rows; one that doesn't sets it to what its bytes
  hold, `bytes / LINE_ROOM`, where it never bites. Its live lines keep their
  own `bytes`. A refresh stops following pages when its staging window
  fills, or the next whole page does not fit; its cursor lets the person
  read on. A display summary takes its weight from spare window room;
  omit optional summaries before shortening the window or stopping a
  refresh for lack of room.
- **The newest are never lost.** A page that takes a window past a bound
  lets whole lines go, those furthest from what was just read: the newest
  when reading earlier, the earliest when reading later; never the page just
  read. Nothing says how many left. A line let go comes back, whole, when
  read again beside the line next to it (`Thread::older`, `Thread::newer`;
  ../contract/reads.md, section 1). So each end of a window is one of three: it
  reaches its list's end, a page's cursor says more lies there, or the window
  let lines go there (`Edge::Dropped`). A window that let its newest go reads
  no new tail, and shows no provisional line and no pending words until it
  has them back: they belong at an end it doesn't hold. `Thread::latest`
  reads the list's end again and replaces the window with it, for a person
  sent to the end from far away.
- **A kept window cut** to a weight lets its earliest lines go, whole,
  until it weighs no more than that weight, and marks that end
  `Edge::Dropped`. Reading back then reads those lines again beside the
  oldest line held, as above. The newest lines are kept first, as in
  every window. A cut that leaves no line leaves an empty window, which
  its keeper need not keep.
- **A catch-up bounded by pages.** A thread holding its newest end reads
  a new tail in two cases: when the task's document says more was
  committed (`Thread::moved`), or when its application asks, with no
  document to say so (`Thread::catch_up`). It reads from the end,
  staging pages until they meet the held end, then joins them to it.
  With a page bound set (`Thread::with_catch_up`), a tail that has not
  met the held end after that many pages replaces the window, as
  `Thread::latest` does, and its cursor lets the person read on. With
  no bound, the tail replaces the window when staging fills. So a
  conversation kept long ago shows its old end for at most the bound's
  round trips.
- **A read that failed** leaves the window as it was and says which end
  it was for (`Thread::read_failed`), until the next read of that end.

## 5. How a thread shows

- **How a thread shows** (a turn's calls folded to a line each, a call to
  the engine shown as what it made) is the presentation's; the reference
  UI's is ../view.md, section 9.
