# A job's output on its task page

Provisional, 2026-12-04. What a job's task page shows of the processes
its job ran and of their output, and how it follows a running one:
`../../draft/hook-output.md`, 6.3. The reads and the following are
jig's (jig's `client/domain/contract/output.md`); what is kept is the
worker's (`../../domain/worker/output.md`); this is what a person sees
of it, in the browser and, from the same view, in the terminal.

## 1. In one page

- **Its place:** a job's task page is its header, then "Output", then
  its plan (`task.md`, 1). "Output" lists each attempt's processes, how
  each ended and how long it took (2), and the output of the one shown,
  the latest by default (3).
- **Following** (4): the page reads on as its task's document says the
  shown process's output grew, and the log keeps its end in view until
  the reader scrolls up, as a chat's does.
- **As text** (5): each process's bytes as UTF-8, stderr marked apart, a
  gap drawn where it fell, control characters escaped.
- **Reached where the hook matters** (6): a change's merge job among its
  "Its tasks", a goal's close job among those of the change its closer
  makes; a held job's card links its output.
- **Nothing kept by the client:** each read is jig's, from the task's
  output log; leaving the page drops what it read.

## 2. Its processes

- **Read, not watched:** the page lists its task's processes by jig's
  `processes{n}` read (jig's `client/domain/contract/output.md`, 3),
  from its first page, on from each page's `after` until a page has
  none, one read out at a time, holding at most 256 processes; past
  them, the list's last line says "More processes are not shown." It
  lists them as the page opens, from the first page again when a
  delivered frontier names a process it doesn't hold (a later process
  or attempt began, 4), and once more when the task ends.
- **Kept current between lists:** each page of a process's output
  carries that process's place as the read found it (jig's
  `client/domain/contract/output.md`, 4), which replaces its entry, so
  its length and its end are as fresh as the last page read.
- **Drawn** after the header, in a region named "Output": each attempt
  in order under "Attempt N", its processes by number, each a row: its
  label, how it ended and how long it took. A row is a button showing
  that process; the shown one is pressed.
- **How it ended,** its end's ending: "exit N"; "signal N"; "past its
  deadline"; "cancelled". With no end kept: "running since HH:MM", its
  start in the reader's zone as a turn's clock is, while the task's
  frontier names it unended; otherwise "no end kept": it ended with its
  worker, or its wait failed (`../../domain/worker/output.md`, 5), and
  its attempt's failure says how.
- **How long it took,** an ended process's end less its start: "N s"
  under a minute, "M min S s" under an hour, then "H h M min". A
  process with no end kept says none.
- **Its refusals:** a list page saying `gone`, or a gone answer, draws
  the processes it holds and "Its output was dropped with its turns."
  An empty list says "No output yet." while the task lives and "No
  output was kept." once it has ended. A transient refusal (busy,
  unreachable, the read bound, a sign-in) is asked again as the page's
  activity read is, waiting a second and doubling to thirty; any other
  says "Its output cannot be read."

## 3. The process shown

- **Which:** the latest listed by default, the last by attempt then
  process. A row pressed shows its process and holds it as the reader's
  choice until another press or the page is left; while there is no
  choice, a later process listed becomes the one shown.
- **Read from its end:** a process shown is read from its `End`, its
  last page first, as a chat opens at its end. Earlier pages are read
  from the window's first `before` as the reader nears the log's head,
  later ones from its last `after` where the window let the end go, and
  "Latest" reads its `End` again, the window replaced by what it
  answers.
- **Its window** holds whole pages in stream order, each with its
  cursors, at most the conversation's window of chunk and gap bytes
  (`chat/conversation.md`, 2: the limits' `window_bytes` where set, the
  view's draw bound otherwise, `../view.md`, 4). Reading earlier past it
  lets the latest pages go, and the window no longer holds the committed
  end; reading later, or on as it follows, lets the earliest go. A page
  is kept whole, even alone past the bound. One read of the shown
  process is out at a time; what asks for another while it is out waits
  for its answer.
- **Its edges:** the head, held when the window's first page has no
  `before` (it holds the process's begin); the end, held while no later
  page was let go since the window last read on, so the window reaches
  what was committed when it read.
- **Its refusals** are the list's (2), for the shown process alone,
  but for an unknown process, which lists the processes again.

## 4. Following

- **By the task's document** (jig's `client/domain/contract/output.md`,
  5): the page watches its task already (`task.md`, 1). A delivered
  document whose `output` frontier names the shown process at a length
  past what the window holds (its last record's offset and size: a
  chunk's bytes, a gap's `bytes`), or ended while the window holds no
  end, has the page read on from its last `after`, and again while a
  page's process says more was committed than its records reached. It
  reads on only while the window holds the end (3); otherwise "Latest"
  is the way back to it.
- **A later process:** a frontier naming a later process or attempt
  says the shown one has ended. The page reads the rest of it as above
  and lists the processes again (2); while there is no choice (3), the
  latest listed is shown, read from its `End`.
- **The task's ending:** an ended task's document has no frontier, so
  when the task ends the page reads the shown process on once, until a
  page holds its end or answers empty, and lists the processes again. A
  page opened on an ended task reads and follows nothing.
- **The log follows its end** (skein's `ui/web/patches.md`, 1,
  *Following*): the shown process's output is a log that continues past
  its foot while the window lacks the end, so the browser keeps its end
  in view exactly while the window holds it and the reader hasn't
  scrolled up; scrolled up, it stays where the reader is reading. It is
  busy while its read is out or failed. "Latest", after the log as on an
  agent's task's page (`task.md`, 2), shows while the log is away from
  its end, and takes it back there, reading the `End` again where the
  window let it go. The terminal draws no "Latest", as there.

## 5. As text

- **One stream per pipe:** a chunk's runs say which pipe each of its
  bytes came from. The window's bytes of each pipe are decoded as one
  UTF-8 stream across chunks and across the other pipe's runs, so a
  character split by them is drawn whole where its last byte falls. A
  sequence that is invalid, or cut by a gap or by the window's edge, is
  drawn as U+FFFD.
- **Its control characters:** every character of Unicode's category Cc
  but line feed and tab is drawn escaped as `\u{H}`, its code in
  lower-case hexadecimal with no padding, as Rust's `escape_unicode`
  writes it: an escape `\u{1b}`, a carriage return `\u{d}`. Colours are
  later (`../../draft/hook-output.md`, 9).
- **Lines:** a line feed ends a line, whichever pipe it came from. A
  line holds its runs in the order read, each stderr run marked apart.
- **A gap** is a line of its own where it fell: "N bytes not kept
  here.", N a whole number in groups of three.
- **Its end,** once the window holds it, is a last line: "Ended:
  ENDING after DURATION.", in 2's words.
- **Nothing cut:** the window bounds what is drawn (3); a long line
  wraps.

## 6. Reaching it

- **From the task that made it:** a change's merge job is its child,
  among the change's "Its tasks", live and ended (`task.md`, 3); a
  goal's close job is the child of the change its closer makes to
  settle the goal's branch (`../../domain/forge/branches-closer.md`, 1),
  among that change's "Its tasks", which is among the closer's under
  the goal's plan. Its row names it by its kind's title
  (`shared-behaviour.md`, 1, *A task's title on a line*) and links its
  page. These stay after its goal has ended: the goal's page leads to
  its closer, the closer's to its change, the change's to its job.
- **By its address,** live or ended, the same page: an ended job reads
  as any ended task (jig's `client/domain/contract/documents.md`, 7),
  its processes and their output until its turns' horizon, and its
  document until its record's (jig's `protocol/store/retention.md`, 2
  and 7), each read with the access it had while it ran. In the
  terminal, `task show` reads it by its number as it reads any task
  (`../ctl/tools-reads.md`, 1).
- **From its hold:** a job held for its failures keeps 128 bytes of the
  last on its hold (`../../domain/worker/jobs.md`, 4). A held job's card
  ends with the link "Its output" to its task's page, where its latest
  process, the one whose failure held it, is shown: on Needs you and
  Home (`needs-you.md`, 1.2) and under a plan's row (`goal.md`, 2).

## 7. Its words and look

- **Its words,** the page's: "Output", "Attempt N", the endings and
  durations of 2, "Output of LABEL" naming the log, the gap's and the
  end's lines of 5, "Reading its output.", the refusals' and "More
  processes are not shown." of 2, "Latest" as the agent's page's, and
  "Its output" on a held job's card.
- **Its look:** OUTPUT on the region, OUTPUT_PROCESS on a row,
  OUTPUT_LOG on the log, OUTPUT_STDERR on a stderr run, OUTPUT_GAP on a
  gap's line and OUTPUT_END on the end's. `task-pages.css` draws the
  log in the mono face, its lines kept as printed and wrapped, at most
  70% of the window's height and scrolling within itself; a stderr run
  in the held status's colour on a faint ground of the same hue, so it
  is told apart without colour too; a gap's and the end's line muted.
  The terminal draws them by its theme.

## 8. Testing

Focused unless named fuzzy; `../../draft/hook-output.md`, 8, part 6.

- **The domain's step tests** (`../testing.md`, 1): what a job's page
  reads as it opens, the list's pages then the latest's `End`, and no
  output read on any other task's page; each frontier of 4 as the read
  it asks for, or none; one read out at a time; the window's bound and
  edges; a press, the edges' reads and "Latest"; each refusal, a
  transient one asked again; the task's ending read on once.
  Fuzzy: a process's records served in pages of drawn sizes, frontiers
  delivered between them and answers late, the window holding each
  record once in stream order and ending at the process's end.
- **The text's:** each case of 5, a character split across chunks and
  across the other pipe's run, an invalid byte, a carriage return and an
  escape, a gap mid-line. Fuzzy: lines from records of drawn splits
  equal to a naive decoding of the same stream whole.
- **The view's:** the rows, their endings and durations, the shown row
  pressed; the log's name, continuing and busy states and "Latest"'s
  binding; the gap's and end's lines and the stderr look; each
  refusal's words; a job's title on its heading and a plan's rows;
  "Its output" on a held job's card in each place of 6 and on no other
  held card.
- **A goal's close job across its end,** on the real engine (6): the
  engine's domain world reads it by its number, its processes and their
  output while it runs, then again once it, its change, its closer and
  its goal have ended, each of those listed among its requester's ended
  delegates. `task show` and `task list --ended --parent` print them,
  and a party with no role in its project is refused, as while it ran.
  The client world opens its page from the ended goal's page, through
  the closer's and the change's, and by its address.
- **A browser story,** the nineteenth of `../web/testing.md`, 6: a job's page opened
  while its hook prints, following its output to its end, then, its
  goal ended, reached from the goal's page and reopened by its address;
  written and compiled, run after landing.

## 9. Open questions

- **A plan on a job's page:** a job delegates nothing, so its plan is
  always empty. Default: kept, as every task's page has one.
- **A seek:** a reader who wants the middle of a long output walks from
  either end (jig's `client/domain/contract/output.md`, 8).
- **The terminal's keys:** it reads the log as a log, with PgUp and
  PgDn. Default: no key of its own to choose a process but the rows'.
