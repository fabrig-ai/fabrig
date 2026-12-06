# A piece of work

A person’s browser page for a task, with the same shape for any way or recipe. `../../draft/piece-page.md` is the accepted look and wording.

## 1. Address and navigation

`Work { task }` opens at `/work/<task>`, a fixed address using the same decimal and canonicalization rules as `Task { task }` (`../web/addresses.md`, 1). The address contains no project: the open task’s document identifies the project. Any readable task, live or ended, can open here without redirecting by kind. The prior `/<project>/work` entry hint still opens Dashboard; it is not this address.

Home Dashboard’s In flight titles and Landed rows open Work (`work.md`, 1). In flight’s tag continues to unfold the row. The project Work overview’s In flight and Ended rows also open Work. The trail’s first link, “PROJECT · Work”, opens that overview when there is one, otherwise its Home on Dashboard. The next links are the requester chain within the task’s work, root first, up to and including this task’s requester. Each opens that ancestor’s Work page. Parts navigate to Work if tracked or if their own summaries count delegates, otherwise Task. Details always opens the addressed task’s existing Task page; Details is not a second Work layout.

## 2. Layout and acts

Use the accepted drawing (`../../draft/piece-page.md`, 3): a 760 px Home
work column, 40 px between sections (28 px on a phone), on the theme's
variables. The head has the trail and quiet live controls (Pause or
Resume, Close), then tag, title and now line. Titles come from task titles,
never a report or pull title. Trim trail titles past 40 characters. A
root's tag is its retained way; a part's is its retained recipe. Use
Home's offered-way palette, falling back to its recipe tag for an
unoffered part. Unnamed tasks have no tag.

Below the now line, give the full-width 6 px Home segment bar over the
ordinary parts, then one facts line. Use Home's state and owed-red mark;
show done of total (landed of total if every done part landed on a landing
branch), and when it started. Without parts, give the facts alone. When
ended, say landed, done, failed or closed and when, with a landing's short
commit. No raw end or run reason enters the head.

Needs you is one compact signal card per waiting need, newest first.
Reuse Needs you's short question wording and exact Answer link
(`needs-you.md`, 1); show when it was asked, and the asker's title only
for a part. A closer's need stays here; the closer is not a part.

Parts · N lists direct delegates in number (creation) order, excluding
cancelled delegates and generated closers. Reuse Home's In flight grid:
tag, name, reds, progress, count and state. An ended line has no bar and
uses the count column for its end clock. Landed and done get a green
check; set aside (a change that ended with no change), failed and closed
use the draft's end marks. The title link follows section 1.

Timeline follows (section 4). After it, while the task lives and may
receive messages, show Home's Ask line with the label Tell it, words
placeholder “Add to it, change its plan, or ask it something”, and Send.
Use Task's offered message, pause, resume and confirmed close acts
(`task.md`, 4); the text submission is a message, never an inferred
specification edit. An accepted edit to the plan is an amendment event,
not a copy of the amendment. The foot gives the project's offered way's
headline and line, looked up by the work's retained recipe-set name, then
Details. If no such way is offered, the way line is absent. On phones the
tag goes above the 21 px title, Answer under the question, parts follow
Home's mobile grid, and Tell it is absent. Use the existing browser clock.

## 3. Facts and reads

Open the task document and tree by number. Establish project context
from the authorized document, not a previously selected project. Read each
requester by number, stopping when it is this work's root or when no
available document within the same project and work continues the chain.
Stop on an already read number as well. A retained ending is a valid
answer; the lack of an answer is not an empty task.

Read the ordinary direct-delegate set using the live tree/direct group
and the ended delegates, merged by task number with the live copy winning.
Use parent-keyed task lines to supply the parts' tracking, retained
recipe and ordinary counts (Jig's `client/domain/contract/reads.md`, 1.1).
Continue cut windows, without letting a read ending without value replace
a known set. Read the report note in task scope as a goal does, and copy
only its headline. Read open needs in this task's subtree, including a
held closer. The inbox key and asker are distinct facts. The project's ways
supply the tag palette and foot; the piece-reds filter supplies exact owed
counts for this task and its displayed parts (`../../domain/red-findings.md`,
10). The document's `last_activity`, tree deliveries and inbox/forge marks
refresh their affected facts. Read through bounded handles, closing them
on departure or credential change; discard late replies from those handles.
Do not open Details' run, transcript, brief, spend or model reads. No
label, way name or kind decides whether a task qualifies for the page.

The now line is the task's report headline if present; otherwise the
state's sentence in `../../draft/piece-page.md`, 4.1. No brief, report body,
raw hold reason, task or pull request number, model or budget enters the
rendered page. A validated short commit is not a pull request number.

## 4. Timeline

Read Jig's chronological history of this task and the public life of its
ordinary direct delegates; include visible needs asked and answered across
this task's tree. A child's retries and inner events are not this task's
history. For a change and each direct child that is a change, read the
forge's change history (`../../domain/landing-history.md`, 5.4); fetch the
red events blamed on this task (`../../domain/red-findings.md`, 10.1).
Known history remains readable if a title or branch is unavailable; never
substitute a number, current branch or invented actor. Use the existing
outcome and commit as fallback for the task's end if forge history is gone.

Merge wall newest first, ties by ascending source task then event identity,
with a fixed order of source kinds for otherwise equal identities. Merge
from ready ordered heads, advancing empty cut pages, before claiming the
first dozen lines are newest. If a cursor expires reread the open window;
do not append it as the next page. Keep reads within the owners' admission
bounds. Only one event represents a landing shown both by Jig's ending
and forge evidence; the forge supplies the known branch and commit.
Repeats of a run after its first start and a gate's individual proof do
not create new public starts or passed-check lines. Group first starts at
one minute, even across a source page boundary. An operation that begins
a set of required checks supplies one start, and the proof of that set,
not a single gate, supplies one pass.

The words and links follow `../../draft/piece-page.md`, 4.2. Commit and
branch holes use typed landing evidence, not prose. Use a neutral sentence
when an actor is unknown, and omit only the unavailable clause (“Landed.”
without branch evidence, “Tests failed after TITLE landed.” without an
exact count). Keep actually received person's message snippets bounded and
quoted; do not copy any amended plan, internal receipt or person's typed
answer as a choice. Display an accepted choice label or “You answered.”

Use local-day dividers and clock per line, with the three-column rail and
status dots in the accepted drawing (`../../draft/piece-page.md`, 3).
Show 12 lines, not 12 raw records, then Show earlier when more remain.
Reveal 12 more with each activation, reading the next pages as needed.
Each event or grouped sentence draws once, without printing its key.

## 5. Checks

Follow `../../draft/piece-page.md`, 8: focused address and reservation
checks; page reduction with a milestone and an open need, nested parts,
an ended land, new work without a note, and a project's own way; and
focused rendering and merge cases for words, links, direct children, wall
order, day groups and the twelve-line boundary. The browser tier's Home to
piece to part story is compiled here and run after landing.

## 6. Later

The terminal’s Work page, a single replacement for the existing Task layouts, a person’s field separate from the report headline, and timeline search or filters.
