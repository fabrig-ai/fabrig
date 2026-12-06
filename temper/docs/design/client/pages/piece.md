# A piece of work

A person's browser page for any task, at `/work/<task>`, the same whatever way or recipe started it. Its look and words are the accepted draft's (`../../draft/piece-page.md`); this document says how the client builds them. Where the page draws what Home draws, a line of In flight, a Needs you box, a section head, it draws it with Home's own code.

## 1. Address and navigation

`Work { task }` opens at `/work/<task>`, by the same decimal and canonical rules as `Task { task }` (`../web/addresses.md`, 1). The address holds no project: the task's document says which. Any task the person may read opens here, live or ended, whatever its kind. The older `/<project>/work` hint still opens Dashboard; it is not this address.

These link here: Home's In flight titles and Landed rows (`work.md`, 1), the Work overview's In flight and Ended rows, a part's title on this page, and the trail. In flight's tag still unfolds its line in place. The trail's first link, "PROJECT · Work", opens the project's Work overview, or Home's Dashboard where there is none. Then come the task's requesters, from its work's root down to its own requester, each opening its Work. A part's title opens its Work where it is tracked or has delegates of its own, and its Task otherwise, as a single task with no delegates has its transcript there. Details opens the task's Task page, which is no second layout of this one.

## 2. Layout and acts

The drawing is the draft's (`../../draft/piece-page.md`, 3): Home's 760 px work column, 40 px between sections, 28 px on a phone. Every colour is a stylesheet variable, so the page follows the night switch as Home does.

- **The head:** the trail and, while the task is live, its quiet acts: Pause, or Resume in its place while the task is paused, and Close. Then the tag, the title and the now line. The title is the task's title as jig gives it, its name where it was renamed, else its first line (jig's `domain/tasks/README.md`, 3, *Its title*), never a report's or a pull request's; so is every title the page names, the trail's, the parts', the timeline's and the chat's in "Started by you, from your chat “TITLE”.", a renamed chat's name there. A trail title past 40 characters is cut with an ellipsis and shows whole on hover. A root's tag is its way and a part's its recipe, coloured by its place in the project's offer as Home colours it, else as a direct task's recipe tag; a task with no recipe name has no tag.
- **Progress and facts:** with parts, Home's 6 px segmented bar across the column, each part counted done, live or waiting as its row's state says (`work.md`, 1, *How a bar counts*), then the facts line. Without parts, a task that is no change draws the empty track of `work.md`, 1, *No parts yet*, at the bar's 6 px, with the light while its state is running, then the facts line; a change's own page without parts has the facts line alone, and with parts keeps its bar of its tasks. The facts line gives the state's word as Home's line does, paused in `--gf-muted` with the bar as it was, and "running" for a task under way with no parts yet, never "planning" (`work.md`, 1, *A goal's state*); the owed reds' mark; the parts' count, "2 of 3 landed" where every done part landed on a landing branch, else "3 of 4 done"; and since when. An ended task's facts give its outcome and clock as one item, "✓ landed at HH:MM", "✓ done at HH:MM", "✕ failed at HH:MM" or "– closed at HH:MM", and a landing's short commit.
- **Needs you:** one box per need in the task's tree waiting on the person, newest first, 12 px apart, and none when nothing waits. Each is Needs you's box at its smallest (`needs-you.md`, 1): "Needs you", with the asking part's title where the asker is below this task; the question as Needs you words it, and "Answer", Needs you's link to the need's own page; and when it was asked. A held closer's need shows here, and a closer is never a part.
- **Parts · N:** a line per direct delegate, in the order they were made, drawn as Home's In flight line (`work.md`, 1, *A line in flight*). A live part has its tag, its title, its owed reds, Home's bar and count where it has parts of its own, from its line's ordinary tally, Home's empty track where it has none and is no change, with the light while its row says running, no bar and no count where it is a change (`work.md`, 1, *A change's step*), and its state, the first that holds:
  - "waiting on you", in `--gf-signal`, where a need of the reader's waits on it or below it, or it waits on the reader's answer;
  - "paused", held by a placed hold of mode Stop over its own subtree;
  - "waiting", where nothing runs for it (`work.md`, 1, *How a bar counts*): held otherwise; waiting on another party's answer; kept by its own question; kept by its dependencies with no live delegate; or not yet started, waiting for room. Kept by its dependencies (jig's wait on them, which the Tasks page words "Kept by its dependencies"), its hover names them by title, the page's parts' titles, else "task N": "after NAME", "after NAME and NAME", "after NAME, NAME and NAME", and past those jig lists, "N more" as the last;
  - a change's step, where the part is a change;
  - "running".

  Each counts toward the piece's bar as its word says: waiting for the first three, live for the rest. An ended part has no bar, the clock it ended in the count's column, and its outcome in the state's column: "✓ landed" or "✓ done", "– set aside" for a change that ended with nothing kept, "✕ failed" with the ✕ in `--gf-signal`, or "– closed". A part a person closed shows as closed; a part its requester cancelled is left out, and so is a generated closer.
- **Timeline** (section 4).
- **Tell it:** while the task is live and the person may message it, Home's Ask line labelled "Tell it", with the placeholder "Add to it, change its plan, or ask it something", and "Send". Sending is a message to the task, never an edit of its specification.
- **The foot:** the way's headline and line from the project's offered ways, found by the work's recipe set name and absent where the project no longer offers it; then Details.
- **Acts:** Task's message, pause, resume and confirmed close (`task.md`, 4). A task that ended, landed, done, failed or closed, has no acts and no Tell it.
- **On a phone,** under 760 px: the tag above the title and the title at 21 px; "Answer" under the question, at its left; the timeline's columns 40 px, 18 px and the rest, 8 px apart; the parts as Home's lines are on a phone; no Tell it.

## 3. Facts and reads

- **The task:** its document and tree, by number. The project comes from the document, never from a project chosen earlier. Each requester is read by number up the same work, root first, stopping at the work's root, at a requester outside the work and at one already read. A retained ending is an answer; a read with no answer is not an empty task.
- **Its parts:** the tree's direct delegates and the ended delegates' pages, merged by number with the live copy winning. Each part's line gives its tracking, its recipe and its ordinary counts (jig's `client/domain/contract/reads.md`, 1.1). Cut windows are read on, and a read that ends without a value keeps the known set.
- **The now line:** the headline of the task's report note, read in the task's scope as a goal's page reads it, else the state's sentence (`../../draft/piece-page.md`, 4.1). No brief, report body, hold reason, task or pull request number, model or budget reaches the page; a short commit is no pull request number.
- **Its needs:** the inbox's open needs in the task's tree, a held closer's included.
- **Its ways:** the project's offered ways, for the tag and the foot.
- **Its reds:** the forge's findings filtered by piece (`../../domain/red-findings.md`, 10), for the task and each part shown. They give the exact owed counts and the timeline's red lines.
- **Freshness:** the document's `last_activity`, the tree's deliveries and the inbox's and the forge's marks refresh what they touch. Reads close on leaving the page or on a change of sign-in, and their late replies are dropped. Details' reads, runs, transcript, brief, spend and model, are never opened, and no label, way name or kind decides whether a task has this page.

## 4. Timeline

The timeline holds the task's own events and those of its direct parts, from four sources the page merges by wall time:

1. **Jig's timeline of the task** (jig's `domain/tasks/history.md`), a page at a time: its batches of parts, its own and its parts' first starts, a person's words, amendments, holds and releases, and the needs asked and answered anywhere in its tree.
2. **The documents the page holds:** the task's making, from its document, and its end; and each part's end, from its line, a part left out of Parts as cancelled included. The making's line follows the requester: "Started by you." where that is the person; "Started by you, from your chat “TITLE”." where it is the person's chat, whose document the page reads for it; "Planned by TITLE." where it is another task.
3. **The forge's history of each change** among the task and its direct parts, read by change to its end and ordered by wall (`../../domain/landing-history.md`, 5.4).
4. **The piece's findings rows:** a filing line and, once cleared, a clearing line (`../../domain/red-findings.md`, 10.1).

- **Order:** newest first; equal times by ascending task, then by source in the order above, then by event number. A clock that stepped back may put a line out of order, and nothing guards against it.
- **Twelve, then Show earlier:** the page shows the newest 12 lines. "Show earlier" stands under them where more remain, in the look of Home's folded "N more in the last 24 hours". Each press shows 12 more, reading Jig's next page first where the lines would reach past what has been read of it. A refresh builds the lines again from the sources and keeps how many are shown.
- **One line per fact:** a task's end is drawn once, from the forge's landing, with its branch and short commit, or its setting aside where the forge has one, else from its document. Parts' first starts within one minute share a line. A landing operation's checks give one "Checks started", and the proof of its set one "Checks passed"; a gate's own proof and a run's later starts give none.
- **Words and links** follow `../../draft/piece-page.md`, 4.2. A title links as a part's title does. An unknown actor gets a neutral sentence, and only a clause whose fact is missing is left out: "Landed." with no branch, "Tests failed after TITLE landed." with no count. A person's own words are quoted and bounded; an amended plan, a receipt or a typed answer is never copied, and an answer shows its chosen label or "You answered."
- **Its look:** a day label above each day's lines, "Today", "Yesterday", else the weekday and date as the clock form spells them; a clock per line; the draft's three-column rail and dots (3, item 6), a failed end's dot a `--gf-signal` ring and a closed one's a `--gf-line-2` ring, each dot ringed by 3 px of the page's ground.

## 5. Checks

Focused tests in the client's domain and view, as the draft's section 8 lists, each pinning what a person sees: the address and its reservation; a milestone with an open need, a nested part, an ended land, new work without a note and a project's own way; the timeline's words, links, order, day labels and twelve-line window. The states the look request names are pinned too: paused; no need and several; a part with parts of its own; a failed and a closed part; a failed and a closed piece; a day older than yesterday; a long trail title; a part's link. So are the look request `work-states`'s: a piece with no parts yet, running and waiting; a part with none, running and waiting; a change building and one kept by one, two and three dependencies; and the bar counting them, its page's 4 done, 2 live and 4 waiting. The browser tier's story from Home to a piece and its part is compiled with the goal and run after landing.

## 6. Later

The terminal's Work page, a single replacement for the existing Task layouts, a person's field separate from the report headline, and timeline search or filters.
