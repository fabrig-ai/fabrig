# A copy's holdings

Provisional, 2026-12-01, from `../../draft/hint-backstop.md`, sections 5,
8 and 10's rows for temper's copies, revised 2026-12-05 for a file its
person sends a chat (`files.md`, 3.3). Four kinds of work temper's copies
hand a task are holdings of jig's
(`jig/docs/design/domain/tasks/holdings.md`), the forge connector their
owner as it is findings' (`../finding-holdings.md`): a person's yes to a
chat's repair, a work's documents left unsaved as a run ended, each
line a chat hears of its work, and a file its person sent it. Why: each reached its holder as news of
the copy topic alone, merged with the topic's other news past the
inbox's room, so a later one could replace it unread, and nothing knew.

## 1. In one page

- **Four kinds** (2): `repair of change C`, `unsaved documents`, `work
  line K` and `sent file K`, each with its holder, its line and its
  generation.
- **Started** (3) in the decision that tells its holder: the person's
  release of a change's hold or a failed landing gate handed to its
  chat, a save failing as a run ends
  after one that didn't, a line of the chat's work.
- **Settled** (4) when the holder acts on it: its repair offer accepted,
  its documents saved again; a work line, and documents only a person
  can mend, as they are heard.
- **Deferred** (5) by `message`'s defer form naming its subject.
- **The backstop** (6): a repair or unsaved documents unheard is
  signalled again every 30 minutes, retried where blocked, and raised
  after six hours; a work line is quiet and needs none.
- **Read** (7) by `temper ctl task show` and the copy's and the
  documents' records.
- **Kept** (8) as added members of the copy's and the documents'
  records.

## 2. Its holdings

| Subject | Holder | Line | Its record |
|---|---|---|---|
| `repair of change C` | the chat whose copy change C is linked to (`README.md`, 2) | `Person N asks you to repair it at HEAD: WHAT` on release; for a landing gate, `Repair landing gate failure on change C at HEAD`, with the gate's account in the brief (`offers.md`, 5) | the chat's copy |
| `unsaved documents` | the work whose documents' save failed as its run ended, a goal or a chat (`../documents/README.md`, 2) | the failure's news, `Your documents weren't saved as run R ended: WHY. …` (`../documents/README.md`, 4) | the work's documents |
| `work line K` | the chat hearing its work (`following.md`, 3) | the line's words | the chat's copy, its count of lines alone |
| `sent file K` | the chat its person sent file K (`files.md`, 3.1) | `Your person sent NAME, SIZE bytes: …` (`files.md`, 3.3) | the chat's waiting file K |

- **Subjects:** C the change's task number; K, for a work line, the
  copy's count of lines, from 1, one more for each line, never reused,
  and for a sent file the chat's count of sent files (`files.md`, 3.1);
  numbers in decimal.
- **Lines:** cut to 256 bytes at a character's boundary, one line, as
  their news has no control character.
- **Generations:** a repair's and unsaved documents' each its record's
  own count, from 1, one more each time it starts, never reused, kept
  after it ends; a work line's is 1.
- **State:** a repair and unsaved documents keep on their record the
  state a finding's holding keeps (`../finding-holdings.md`, 4 and 10):
  its generation, holder, start, state (delivered, blocked, owed,
  deferred until what and why, or settled), next due instant, whether
  raised, and its receipt. A work line keeps nothing on the record but
  the count: jig keeps it until it is heard, and its owner settles it
  then (4).
- **A sent file's** holding is started, settled and kept as `files.md`,
  3.3 says: started, generation 1, as the file is admitted, waking the
  chat; settled once a workspace has the file, as it is replaced, or as
  its chat closes; its state a repair's, on the waiting file's record;
  deferred and backstopped as a repair is (5 and 6).

## 3. Started

In the decision that tells its holder, whatever its news does, the root
sends jig the next generation's `hold`
(`jig/docs/design/domain/tasks/holdings.md`, 8):

- **a repair,** where a failed landing gate's repair goes to the chat,
  or where the person releases change C's hold for it (`offers.md`, 5).
  The change waits for the chat. A repair holding still live at that
  chat is settled first; a repeated hand of the same failure starts
  nothing.
- **unsaved documents,** where a save as a run ended is refused, stale
  or failed (`../documents/README.md`, 4, *Failures*) and the work's
  record, before it, said its last save was saved or held none. A save
  failing while the work's last outcome is already a failure starts
  nothing and leaves its live holding as it is, its news sent as
  before: so a ref left stale, failing at every run's end, wakes no run
  by itself. A delivery's failure is its call's answer, and starts none.
- **a work line,** as its news is sent (`following.md`, 3), quiet: its
  `hold` says `wakes: false`
  (`jig/docs/design/domain/tasks/holdings.md`, 3), so it wakes nothing,
  as its news never did, and the chat's next turn hears it from its
  page or its brief's *What you hold*.

A repair's and unsaved documents' entries wake their holder at once
(`jig/docs/design/domain/tasks/holdings.md`, 3). jig admits the `hold`,
and the holding is **delivered**, or refuses it, `holding { refused }` in
that decision: a repair or unsaved documents is then **blocked**, and the
backstop retries it (6); a work line jig refuses is not kept, its news
carrying it as before (`following.md`, 3, *Every line read*). A chat's
work lines take their room in its live holdings' bound as any; a repair
or unsaved documents they leave blocked is signalled and retried as any
blocked one, and its signal wakes the chat, whose turn hears the lines.

## 4. Settled

In the decision of the act, the root sends the `settle` of the kept
generation, and the record says settled:

- **a repair:** its chat's repair offer for change C accepted
  (`offers.md`, 5, *Accepted*), the chat having acted; or change C no
  longer waiting for that chat's repair: held for it again, its repair
  refused or stale, landed, closed, or released to temper's repairs as
  the chat closes (`offers.md`, 5, *Closing the chat*). Acceptance also
  tells the chat quietly which offer was accepted and starts its applying
  status in the same decision (7);
- **unsaved documents,** once heard, by a later save of the work that
  doesn't fail, at a delivery or as a run ends, a commit landed or none
  needed; or, where the work's last save is stale, as it is heard: on
  its receipt, or by that stale save where it was heard already, since
  only a person can put the ref back (`../documents/README.md`, 4,
  *stale*);
- **a work line:** on its receipt, `holding { heard }`, in that
  decision, so it is never owed and never reminded;
- **its holder's end:** jig ends it and tells the owner `ended`, and the
  record says settled.

A fence that commits after a settle reopens nothing
(`jig/docs/design/domain/tasks/holdings.md`, 5).

## 5. Deferred

- **By its holder's `message`,** the defer form naming its subject
  (`jig/docs/design/domain/tasks/deferrals.md`, 3): `repair of change C`
  or `unsaved documents`, at most six hours. jig tells the owner
  `holding { deferred }` with what it waits for and why, and the record
  says deferred.
- **Met or dead,** as a finding's (`../finding-holdings.md`, 6): jig's met
  entry wakes the holder; dead, it is owed again; either way the owner
  hears `deferral_ended` and the record says owed.
- **A work line,** settled as it is heard, is never deferred: a `defer`
  naming one still live, which jig admits as any connector holding's,
  settles it on its `deferred`, since naming it shows the chat has it;
  one already settled is refused as no holding of the task's.

## 6. The backstop

As findings' (`../finding-holdings.md`, 8), for a repair and unsaved
documents:

- **Its pace** is 30 minutes, for every holder alike (the user,
  2026-12-01).
- **Due:** unheard, delivered or blocked and not raised, 30 minutes
  after its start, then 30 minutes after each signal, its instant kept
  on its record, so that after a restart what is overdue is due at once.
- **A page a decision,** shared with findings': past the forge's one
  wall deadline, one decision takes the 32 due earliest of findings'
  and copies' holdings together, and leaves the rest due for the next.
- **Each one:** six hours or more since its start, raised, and neither
  signalled nor retried again; blocked, its `hold` sent again, the same
  generation; delivered, in its holder's signal; then due 30 minutes
  on.
- **One signal a holder:** each holder with delivered holdings of these
  kinds in the page hears one news through its copy topic's
  subscription (`../forge/topics.md`, 1.1), made as a failed save makes
  it where the holder has none, class `Wakes`, merged, carrying no work:
  `You hold K items not heard yet: repair of change C, unsaved documents.`
  (`1 item`), its subjects in the order they started. A repeat whose
  words are those of the merged news still waiting changes nothing
  (`jig/docs/design/domain/tasks/messages.md`, 2). With no subscription
  to be had, nothing is sent: the holding's entry still offers it at the
  holder's next run.
- **Six hours, then its person:** raised, a holding is shown on its
  holder's reads (7), naming why it was never heard, `blocked` or
  `offered and never taken`; its holder's next brief still lists it where
  it is delivered. Raised leaves when the holding is heard, deferred,
  settled or starts again.
- **Not the backstop's:** owed holdings, which jig reminds every 30
  minutes; deferred ones; settled ones; a work line, quiet, offered by
  its entry to the chat's next turn, which needs no signal, and raised
  to no one, since the chat's timeline keeps each line for its person
  (`following.md`, 3).

## 7. Read

- **The applying repair:** the copy read's linked change names the
  accepted offer in `applying_repair` while the change holds its repair
  update. The copy and Needs you no longer list that offer as standing.
  The number clears when the finish job applies the repair or the update
  is abandoned, including after a stale push's readback. The change is
  not landed until it merges (`offers.md`, 5 and 6).
- **`temper ctl task show`** on the holder prints, under its copy for a
  chat and under its documents for either work, each repair's or unsaved
  documents' holding that isn't settled: `holding: SUBJECT, generation
  G, STATE`, STATE in the words `../finding-holdings.md`, 9 gives a
  finding's (`unheard since TIME`, `blocked since TIME`, `owed: heard by
  attempt A at TIME`, `deferred until UNTIL, because WHY`), with `,
  raised: not heard in six hours` where raised.
- **On the client wire,** the chat's copy record and the work's
  documents record each gain their holding, as a finding's row carries
  its delivery (`../../client/forge/records.md`, 7): fields added,
  version frozen.

## 8. Kept

- **Added, never moved** (`skein/docs/design/data/codec/layouts.md`): the
  copy's record gains its repair holding, none by default, and its count
  of lines, `= 0`; the documents' record gains its unsaved documents
  holding, none by default.
- **A record of the build before** has none: an approval it told and a
  failure it reported stay their news alone, as before, and are
  signalled by no backstop.
- **A restart** keeps each holding on its record and jig's side on the
  holder's; the forge's deadline is armed again from the due instants.
- **One decision for both halves:** a start and its `hold`, jig's receipt
  and the record's owed, a settle and its `settle`, as findings' are
  (`../finding-holdings.md`, 10).

## 9. The world

Focused, in temper's engine domain world (`temper/tests/engine/domain/`),
for each kind: started; heard; owed and reminded (a repair and unsaved
documents); deferred and its met and dead ends (the same); settled by
each act of 4; and recovered after a lost signal: its news merged away
past the holder's inbox, or its `hold` refused, and the backstop's
signal or retry bringing it to the holder within a pace. A work line
wakes nothing, is heard by the chat's next turn from its page or brief
and settled then, never reminded; two lines whose news merged are both
heard. A save failing again starts nothing; a stale one is settled as it
is heard. Raised at six hours, shown by `task show`. A finding deferred
by its holder's `message` keeps its deferral as `finding defer`'s.

## 10. Later

- **A raised copy's holding in Needs you** (the draft, 8): kept on its
  holder's record and shown on its holder's reads alone (6); a card for
  the chat's person, or the project's owners for a goal's documents,
  follows in the chat pages' own design (`following.md`, 10).
