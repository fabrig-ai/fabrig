Contract: the shapes vocabulary, `smith/3`, its words' meanings, a shape's text and the vocabulary file's form; the `smith-shapes` kit, the worlds of smith, jig and temper that print shapes, jig's classes of a stored call's answer, and the shapes reader (`tools/shapes`) depend on it.

# Shapes: what smith's worlds reached, in words

The vocabulary in which smith's worlds, and the jig and temper worlds that run smith's fake model, count what their completions reached. A deployment's runs are read in the same words by the [shapes reader](../../../../tools/shapes/README.md), whose [command line](../../../../tools/shapes/cli.md) gives the form of the lines a sweep prints, so that the shapes a deployment hits and the worlds' samples missed can be named. The list of words is the file `smith/testing/smith-shapes/vocabulary.txt`; this document holds what each means and the file's form.

## A shape

- **One completion:** the calls of one answer of the model, in the order it made them, with what came of each, in the run whose completion it is. A completion with no call is a shape too.
- **Each call:** its tool; its answer's kind; and, for each reference it carries, in the order path, offset, job, task, question, message, the reference and its class.
- **Its run:** the run's end class, its next begin reason, and the kind of message that woke it, in the words of jig's task activity: the end of the attempt whose completion it is, the reason the task's next attempt began, and, where that reason is a message, the kind of that message. Every world writes `unknown` for each, since no world counts them yet; the shapes reader fills them from a deployment's activity.
- **Its text,** as a sweep writes it: the calls joined by `,`, each `TOOL:ANSWER` followed by `:REFERENCE=CLASS` for each reference, or `text` for a completion with no call; then ` end=END begin=BEGIN wake=WAKE`. So `job:unknown_job:job=consumed,write:not_run_after_failure:path=live,read:ok:path=live:offset=unissued end=unknown begin=unknown wake=unknown`; and a drawn `message` to a task never issued, refused for its reference, `message:no_reference:task=unissued end=unknown begin=unknown wake=unknown`.

## The words

- **Tools:** `read`, `list`, `search`, `write`, `edit`, `remove`, `shell`, `job`; jig's and temper's reading and messaging tools, `read_task`, `message`, `subscribe`, `mark_read`; `delegated` for any other tool its host serves; `unknown` for a name the session offers no tool for.
- **Answers,** by what came of the call:
  - **done:** `ok`, a file tool's or a search's result; `search_timed_out`, hits cut by the search's deadline; for `shell` and `job`, `running`, `exited` (exit 0), `exit_nonzero`, `signalled`, `command_timed_out`, `stopped`, `cancelled`, `interrupted`;
  - **refused by the tools:** `not_granted`, `too_long`, `outside`, `read_only`, `protected`, `not_found`, `not_file`, `not_directory`, `linked`, `not_empty`, `nul_byte`, `too_large`, `not_read`, `stale`, `edit_no_match`, `edit_ambiguous`, `edit_unchanged`, `failed`, `timed_out`, `busy`, and `cancelled` for an operation cancelled before its end;
  - **invalid:** `unknown_tool`; `malformed`, a call that isn't an object, misses a field or holds one of the wrong type or value, or nests a sub-agent; `call_too_large`; `cut_off`; `unknown_job`; `jobs_full`;
  - **by the session:** `not_run_outside_choice`, `not_run_after_failure`, `not_run_stopped`, `withdrawn`, `delegated` for the answer of a delegated call whose tool is `delegated`, `unanswered` for a call its completion's end left with none.
  - **by jig's and temper's tools,** for a call whose tool is one of their four, by what the product answered; a world that sees only the answer's text classes it by the product's own texts and keeps the word alone:
    - **done:** `read`, a task read; `sent`, a message sent; `subscribed`; `marked`, words recorded read;
    - **refused:** `no_reference`, a task the caller holds no reference to, issued or not (a task read's `no reference`, a message's missing reference, a subscription's target it neither references nor may read); `recipient_ended`, a message to a task that has ended; `question_answered`, an answer to a question already answered; `not_unread`, a `mark_read` naming no unrecorded words; `refused`, any other refusal of these tools.
- **References:** `path`, `offset`, `job`; `task`, a task number (a task read's, a message's target, a subscription's); `question`, an answer's question; `message`, a message number `mark_read` names.
- **Classes:** `live`, `stale`, `held`, `consumed`, `before_opening`, `foreign`, `unissued`, `ended`, `unknown`. A class is the world's knowledge as the call's answer arrives: an earlier call of the same answer may change what it names. Only a field a call carries is a reference: a read with no offset names none.
  - **A job:** `live`, a job of this session's kit, running; `held`, one that has ended, its end not yet read, so its cell is still held; `consumed`, one whose last answer, its end, has been given, so its cell is free; `before_opening`, a number at or below the one the session was opened with, which its transcript restored, from an earlier kit; `foreign`, a number this session's kit never issued and another session's did; `unissued`, a number no session in the world issued; `unknown`, a call the translator refuses before it names a job.
  - **A path,** the call's `path` as the tools resolve it: `live`, a file or directory the session's workspace holds; `stale`, one it held earlier in the case and holds no longer; `foreign`, a place outside the session's workspace; `unissued`, one it never held, the drawn agent's never-issued path among them; `unknown`, a call refused before it names a path.
  - **An offset,** a read's `offset` against the file its call names: `live`, a line the file holds; `unissued`, past its last line; `unknown`, a file the workspace doesn't hold, or a call refused before it names an offset.
  - **A number** (a task, a question, a message): `live`, one the run was shown whose task the world knows is live; `ended`, a task that had ended when the call was made; `foreign`, a question drawn from another task's labels by its foreign weight; `unissued`, one never issued; `unknown`, one the world can't tell.
- **Run fields,** as `temper ctl task activity --json` prints a task's rows:
  - **ends,** the attempt's `run_ended` end, by its tag: `parked`, `finished`, `cancelled`, `refused`, `failed`, `suspended`;
  - **begins,** the next attempt's `run_began` why, by its tag: `made`, `ready`, `message`, `released`, `retry`, `narrowed`, `changed`; and `none` where the task ended with no attempt after;
  - **wakes,** the kind of the message a `message` begin names, by its tag: `question_owed`, `nothing_awaited`, `settings_decision`, `escalation`, `proposal`, `person_stalled`, `proposal_decision`, `question_answered`, `question_ended`, `words`, `effect_not_made`, `amendment`, `question`, `answer`, `notice`, `timer`, `news`, `result`, `met`; and `none` where the next begin is not a message;
  - and `unknown` in each, for anything else and wherever the field isn't known.

## Counted per case

- **Each sweep that plays a fake model** folds each case's shapes into a count of its own, named for the sweep, in vocabulary `smith/3`: each shape counts the cases that reached it, once a case however often, beside the cases run.
- **Every completion of the case,** each session's and each sub-agent's, drawn or scripted.
- **Written** after the last case, as skein's sweeps write them, in every mode.
- **Read by its reach checks too.** The cases in which each answer and each class fell come from the same case's shapes, so a sweep's reach check over answers and classes reads the count it writes.

## Versioned

- **`smith/3`** is this document's list. A word added, removed or given another meaning, or a shape's text written otherwise, moves the version, and the shapes a sweep writes name the version they are in. `smith/2` was the list whose run fields held `unknown` alone; every world writes `smith/3` now, and no code keeps `smith/2`.
- **One list, in one file:** `smith/testing/smith-shapes/vocabulary.txt`. Its first line is the version; then one line per field, in the order `tool`, `answer`, `reference`, `class`, `end`, `begin`, `wake`: the field's name and its words, each separated by one space, in this document's order for the run fields and in the order the kit declares them for the rest. It ends with a newline, and holds nothing else.
- **Its readers:** the `smith-shapes` test kit holds the words as its enumerations, which smith's, jig's and temper's worlds use, never a list of their own; a focused test holds the kit's version and its tool, answer, reference and class words equal to the file's, line by line. The activity's answer words, written by jig's decoder, are tested to be among the file's answers. The shapes reader reads the file itself. No list is taken from a deployment.
- **Nothing raw:** a shape holds only these words, never a path, a value or an id the world drew or a deployment's run named.

## Why

- **One completion, not one run.** A run's whole sequence of completions almost never repeats, so a count of run-long tuples would be ones, and nothing read against a deployment would match. A completion's calls, with what came of them, repeat, and the run's fields keep the context a deployment's reader needs.
- **Answers by kind, not by text.** The rendered text names paths and numbers. A kind is what the product decided, and what a deployment's archived turn holds typed.
- **The counts' words, the checks' words.** A reach check that counted answers on its own would be a second tally of the same thing; reading the shapes keeps one.
- **Run fields in jig's activity words,** not smith's own words for a session's end: a deployment's activity names jig's end classes, begin reasons and wakes, and a smith word for them would be a second vocabulary for one thing. The tags alone, never an end's failure class or a suspension's why, so that each word is one the activity always prints.
- **A file, not only enumerations.** The shapes reader is a script that links no Rust, and the activity's answer words are written by jig's decoder, which links no test kit. One file all three are checked against keeps one list; the kit's enumerations stay, since its worlds name the words as types.
- **`busy` stays a word** though no world sets it up, since no valid session reaches it: it is kept for a future product path.
