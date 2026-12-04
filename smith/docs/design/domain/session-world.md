# The session world

skein's fake LLM provider, whose completions a script draws (tool calls,
malformed input, calls cut off at the output limit, oversized reasoning
items, usage reported and not, every class of failure with each timeout
phase, streaming), the tools domain with the machine's faces, and a
scripted opener that continues, closes, aborts, narrows the tool choice
and answers delegated calls. Windows are small, so a conversation
compacts within a few turns and long stories stay within the suites'
budgets.

## 1. Stories

- **Its stories:**
  - a conversation that yields and is continued;
  - reads in parallel and a write alone; more adjacent reads than
    `parallel_tools`, the rest run in the next batch;
  - edits of several files and a command in one completion, run in call
    order; an edit among them that does not match, the writes and the
    command after it answered as not run, naming it by its position and
    its tool, and a read after it run; the same after an edit answered
    `unchanged` and after a read answered `invalid`; a command that exits
    non-zero, the writes after it run;
  - a command answered `running` while the session reads, edits and
    completes, then read to its end with `job`; a `job` call with the
    default wait beside reads, answered `running` once they have
    answered; a `job` call before an edit and one after a command, in one
    response, each answered at once; a `job` call alone, and `job` calls
    alone in their response, each waiting for its job's end; a `job`
    with `stop` alone in its batch; jobs cancelled by the opener before another
    writer, `cancelled` at their next read; a session closing with a job
    running, telling its `job.ended`; four held jobs and a fifth yielding
    command refused; a `job` call naming a number never issued, and one
    before a write with a read after it; a job read to its end and polled
    again, `consumed`;
  - a delegated answer that arrives after its withdraw;
  - every failure class retried or given up; head and idle timeouts
    retried, a whole-call expiry not; a full pool waited for;
  - a call cut off at the output limit, answered and made again; an
    oversized reasoning item failing, and dropped where opted in;
  - a budget crossed mid-turn, and one that leaves no room for a
    compaction;
  - a session opened from a transcript, and each refusal of one; one
    opened from a window turn; one whose tail holds a call its opener
    withheld at closing, answered by the opener as it opens; a window
    carried over from another dialect, account and backend, compacted on
    the charter's LLM with no opaque block sent;
  - an exhausted account, a refused one and an unsupported request,
    each failing at once with no retry, and an unauthorised credential
    answered by a refreshed grant; an unauthorised key failing at once,
    except when a newer generation is already held;
  - a conversation compacted at the threshold, and after a context too
    long; context too long on the compaction, failing; calls in a
    compaction's answer not run; a request skein finds too large, taken
    once as context too long;
  - the appended count at the window's measured ratio: a window whose
    prompts the provider counts at several bytes a token, then a turn
    whose results it counts at one byte a token, admitted by the check
    and refused unsent by the guard, then compacted within its window;
    a turn whose new part measures just within the line, sent; a
    completion of the most output just within the line, then its
    compaction fitting; a ratio below one byte a token, or above
    `TOKEN_BYTES`, taken at that bound;
  - a compaction asked with `None` and the window's tools; one in a
    conversation narrowed to `Only`, whose new window asks with `Only`
    again; a child's final turn falling due during a compaction;
  - a summary of several text blocks, opening its window after the task
    and the preamble, separated by blank lines; a summary cut at the
    output limit, opening its window as written; a refused compaction,
    and ones with no text, cut and not, each failing with its fault and
    telling no turn;
  - a wind-down offering only some tools, with a call outside them; a
    child's final turn answered with `stop: budget`;
  - a sub-agent's spend counted once; cache writes priced at their own
    rate; usage not reported, told apart from zero; a prompt's size
    taken as the sum of its disjoint input and cache counts.

## 2. Memory

- **Memory:** fixed scenarios measure one total peak each, including
  ownership handed to the parent until it releases it, under a ceiling
  with headroom (skein/docs/foundation/programming-model.md, 6.3). The recorded turn's `Turn`
  and `Kind` cells have one exact type-size contract check,
  `TURN_KIND_SIZE`, 192 bytes together on x86_64, for every recorded
  turn. It uses neither an allocator peak nor a scenario ceiling;
  a type's size never moves a memory ceiling.

## 3. Referee

- **Its referee:**
  - every call answered once, in call order;
  - turns told in order, each after its calls settled;
  - budgets exceeded by at most one completion;
  - every prompt of a conversation carrying its affinity, and distinct
    conversations distinct ones;
  - within a window, each prompt extending the one before; one window
    boundary per compaction; every compaction asked with `None`;
  - every job's end told once, and no job running once its session has
    closed;
  - no prompt whose bound exceeds its window, and no prompt, a
    compaction's included, whose size as the provider reports it does;
  - no ordinary completion made whose check, as `session-context.md`, 1.1 counts it, passes
    the threshold, and none sent whose reported prompt passes the line;
  - no failure detail in a prompt.

## 4. Provider counts and drawn calls

- **The provider counts tokens from bytes.** Where a story or the fuzzy
  suite reports usage, the world's LLM effect gives each block a
  rendered size, drawn at least its counted bytes, and counts its tokens
  at a ratio it draws between one byte of that size a token and
  `TOKEN_BYTES`, so that the appended count's error reaches its bounds
  both ways. It applies the guard as the protocol layer does, from that
  rendered size (`session-context.md`, 1.1).
- **Its drawn calls name every tool the session offers,** each with
  every field the product decodes, and the refusals they target come
  with their setups (`smith/docs/design/drawn-agent.md`, 2 to 4).

## 5. Yielding commands and held jobs

- **A yielding command outlasts its yield on the world's clock.** A
  command's end is drawn from `Settings::tool`, as every operation's is,
  and nothing really sleeps. One whose end comes after its yield is held
  as a job once its yield passes: io answers it `Held`, with nothing
  written yet, and runs it on to its drawn end, when it writes its
  output whole, or to its deadline, when it has written nothing. One
  that ends within its yield is answered as a command without one. io
  answers each act on a held job as the tools ask (`tools.md`, 5): a
  read once the job ends or its wait passes, whichever is first, with
  the output not yet read; a hastened read at once; a stop `stopped`, or
  with its end if it had ended; a cancel `cancelled`, or with its end if
  that won the race. A held job takes no place in any batch and keeps no
  session from yielding. A session's close ends it.
- **Its jobs are held in the session's cells** (the tools' `jobs` in
  the world's limits): four in the calm settings, the stories and the
  gate's noisy settings, and from one to four in a campaign's, drawn
  for each seed after every other draw. So the tools refuse at their
  entrance a yielding command while every cell is held, and a `job`
  call naming a number its session doesn't hold (`session.md`, section 5).

## 6. The gate's and a campaign's noisy settings

- **The gate's noisy settings and a campaign's:** the sweep draws the
  gate's where `gate()` holds, a campaign's otherwise
  (`skein/docs/design/testing/sweeps.md`, 4.2 and 4.3), so a
  campaign's case and its replay draw the same. A gate session is
  short: up to 6 turns and 5 tool rounds, a delegated call's latency up
  to 3000 ms, all three families granted. A campaign's draw up to 20 of
  each, the drawn cells and a latency up to 6000 ms, and an eighth of
  its worlds grant `shell` and `job` alone, one call per answer, with
  up to 1200 cached tokens read and 512 written, not 600 and 80. Fixed
  loops and pinned seeds take the gate's in every mode.
  - **A follow-up body at the gate:** outside the rewrite-heavy worlds,
    where the drawn malformed chance is 200–214 per mille, three
    ordinary menu entries use the fixture's two-line guide, a short
    read window, a yielding command and the job slot.
  - **Why a follow-up body:** the short conversations can draw a
    continuation offset and a job call's number from their results.
  - **Why a drawn bound:** a gate session rarely holds two jobs at
    once, so four cells never fill at its seeds. A drawn bound, a tiny
    limit for a count (`smith/docs/design/testing.md`, 6), reaches the
    same refusal through the same code, given room to hold more jobs
    than the cells: a campaign's.
  - **Why some worlds grant only `shell` and `job`:** a `consumed` job
    needs a launch, a read to its end and a second poll in separate
    turns, and a withdraw needs an answer still in flight: room those
    worlds and the longer latency give a campaign.
  - **Why not at the gate:** there that room reached full cells in 2 of
    1000 cases, `consumed` and an answer after its withdraw, for most
    of the 57% the sweep's instructions grew from 11-26 to 11-28. The
    gate doesn't pay every time for a rare case a story covers (the
    user, 2026-11-29): the stories above check each at every gate, and
    the seeds stay 1000. Turned down: more seeds, a budget.

## 7. Job answers and rendered outcomes

- **Its referee takes a running job's answers.** A yielding command's
  `running` answer is what comes of it, naming its session's next job
  number, and a `job` call's answer names the job the call asked for.
- **It renders a tool's outcome as the product does.** Each owned
  outcome reaches the model as `smith-protocol-llm` renders it
  (`../protocol/llm.md`, 5), at the bound the product derives for a
  rendered result (`../protocol/llm.md`, 8), with the same failure flag. So
  the model reads “job N running; use `job` for output and exit.”, `job N
  output since its last answer:` and a read's `[next line N]` as a
  deployment's model does, and a drawn call can name what they name.
  The world's other results, a delegated call's text, a malformed call
  and a call withdrawn or not run, keep the world's words.
  - **Why:** the world's own words were the outcome's debug print. They
    named no job as the product does, so nothing drawn could find one,
    and they marked a running job a failure where the product doesn't.

## 8. Job classes

- **It classifies the job each drawn `job` call names,** as the
  answer arrives, against what the world knows of its sessions' jobs:
  - `live`: a job of this session's kit, running;
  - `held`: one that has ended, its end not yet read, so its cell is
    still held;
  - `consumed`: one whose last answer, its end, has been given, so its
    cell is free;
  - `before_opening`: a number at or below the one the session was
    opened with, which its transcript restored, from an earlier kit;
  - `foreign`: a number this session's kit never issued and another
    session's did;
  - `unissued`: a number no session in the world issued;
  - `unknown`: a call the translator refuses before it names a job.

  The class goes beside the answer the tools gave that call, in the
  world's record of the call.
  - **A mention isn't a lifetime.** A class is the world's knowledge as
    the answer arrives. An earlier call of the same answer may read the
    job to its end first, and a number past the largest the model was
    shown may be issued by a yielding command earlier in the batch. So
    the referee asks only what holds whatever the batch does: a call
    naming a `consumed` or `before_opening` job is answered as naming an
    unknown job, since a kit never issues a number twice.
  - **Why the world:** the fake that draws the call knows only the
    delimiters around a number (`skein/docs/design/testing/fakes/llm.md`,
    1). Only the world knows a job's life, its kit and the other
    sessions.

## 9. The fuzzy suite

- **The fuzzy suite** draws usage, appended sizes, rendered sizes and
  those ratios, and checks that no request's bound or reported size
  exceeds its window, that none sent passes the line, and that no
  session ends for its history's length.
  - **It counts three shapes over its seeds.** First, a completion in
    which the tools refuse a call at their entrance, before a write,
    with a read after it. Its outcome is counted with it: the write
    answered not run, naming the refused call, and the read answered by
    what came of it, having started in the next batch, which reserved
    its own room (`session.md`, section 5). The session's check at the read's result
    stops the world where it started without. Second, the `job` calls
    answered as naming an unknown job. Third, the yielding commands
    refused because every cell was held.
  - **Its reach check asks for the first two** at the gate's seeds,
    beside the ends, stops, failures and races it already asks for,
    but an answer after its withdraw: that and full cells are the
    stories'.
  - **It counts the classes of the jobs drawn calls name,** each with
    the answer its call got, prints them, and asks for `live` and
    `unissued` at the gate's seeds. `consumed` is the stories'.
    `before_opening` needs a session opened from a transcript, which
    the sweep doesn't draw, so it is printed, not asked for.
  - **In a campaign** it prints these counts and asks for none
    (skein/docs/design/testing/sweeps.md, 4.5). A campaign sums only a fault sweep's reach
    (`tools/tiers/campaign.md`, 3), so none reaches its report
    (`session.md`, section 11).
  - **It counts the shapes its completions reached,** and asks for each
    refusal it targets (`smith/docs/design/shapes.md`, 4;
    `smith/docs/design/drawn-agent.md`, 8).
