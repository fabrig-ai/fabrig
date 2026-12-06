# One door: a chat in its own copy, with ways as its exits

Draft, 2026-11-29, from a session with the user that day. How a person starts work on code, now that a repository's ways say how work runs ([ways.md](ways.md)) and any project can use temper ([any-project.md](any-project.md)). The user: the terminal should have "mostly 2 paths": Ask temper, for configuration and "helping understanding the user how to use temper"; and "some sort of unified '/new' session, which would be always about code production", "understanding and/or changing code or making plans to do so", with "an agent attached to a project workspace", "having access to the code", which "is basically part of what the 'One agent in its own copy' milestone is about". "That's a single entry point. From there you could just pair directly as a most bare-bones coding agents, or you could walk any rung you want": "talk about some change you want and 'hand it over'", or "produce a whole draft and schedule it as a milestone". The session that starts work might be "responsible" for it, or "at least be able to watch it", and "possibly answer product questions about it, the ones that don't need the user". The same day the user said yes to this draft's picks: a hand-over's or a milestone's requester is the chat, while Land this stays the person's; the chat hears its work always, answers what it can and suggests the rest; "Pair" retires as a way's name; bare words start a chat once a project is chosen ("a cheap one that we can change easily if needed"); and one door in the terminal, with no shortcut that starts a way directly. On following: "I'd like automatic handovers to be off by default, and we won't expose knobs about that just yet", "it'd be just a config switch. Later we'll focus on this part specifically." It takes up `ways.md`, section 12 (how a person meets ways) for starting work and section 14's moves between ways mid-work, and `archive/pair.md`, section 6's handing over from a pair. It revises [archive/pair.md](archive/pair.md), [ways.md](ways.md), [ways-recipes.md](ways-recipes.md), [ways-temper-dir.md](ways-temper-dir.md), [milestones.md](milestones.md), [any-project.md](any-project.md), [tui-design-session.md](tui-design-session.md), [ask-temper.md](ask-temper.md) and [whole-story.md](whole-story.md) as section 11 says, and wins where they differ until its plans fold it in. Its milestones are [one-door.execution.md](one-door.execution.md), and its reasons [one-door.notes.md](one-door.notes.md).

## 1. In one page

- **Two doors in the terminal, and on the web** (section 3): Ask temper, for how temper runs; and a chat, for code. Bare words on the launchpad start a chat once a project is chosen.
- **A chat is an agent in a conversation holding a copy of the repository** (3.1): `archive/pair.md`'s pair, as its sections 3.1 to 3.3 and 3.8 draw it, for anything about the code: reading it, changing it, planning a change. A design session is a chat.
- **Ways are its exits, not its entrances** (section 4). Talking comes first; the way is picked once the work's shape is known, often on the agent's suggestion.
- **Every exit is an offer,** as Land this is today (4.1): the agent prepares it, the person accepts it, and code starts the way, with no agent turn. The chat's agent has no tool that starts or lands work.
- **An offer carries a checked commit of the copy, the chat's documents, a title and words** (4.2). Each way says what it takes: the diff, the branch, the words, or the documents. Every offer runs the project's delivery check, whatever it carries.
- **A piece of work's own documents live in a git ref of its own** (3.3): a chat's draft, a goal's plan. Never on a branch, in the history or in a pull request; where the project's guide names a place for drafts, a draft is the project's file there instead.
- **Land this stays the person's change** (section 5). A hand-over or a milestone is the chat's delegate, so its results and questions reach the chat first.
- **The chat follows what it started** (section 6): it hears its work, decides what its work's way lets agents decide, and passes the rest to its person with its suggested answer. It lives until its person closes it, as a chat does today, and each wake resumes its conversation.
- **In `.temper/`** (section 7): `ways.toml` gains the chat's recipe, `[chat]`, and `offer` lists its exits. Pair's way becomes the stock way `land`. "Pair" names no way.
- **Direct starts stay** for scripts, standing roles and `temper ctl` (`ways.md`, section 4).
- **The story** (section 9): one door, many exits, and three dials, never a rung or a profile.

## 2. Today

- **Chats come in kinds,** each its own way in: in the terminal, `/change` (a chat that delegates a change), `/draft` (a design session, a chat with the drafter), `/ask` (Ask temper) and `/talk` (a standing role) (`../client/tui/pages/launchpad.md`, section 7); on the web, "+ New change" and New's templates.
- **A chat converses and inspects:** its tools are "most", `deliver` and `message` among them, and it delegates work with `goal` and `change` (`../domain/agent/agents.md`, its opening table; `../domain/agent/tools-goal.md`, 1). Its delegates' results and questions reach it. It ends when its person closes it.
- **A design session's draft is one document in the store,** beside its chat (`../domain/agent/agents.md`, section 3; `../client/pages/chat/document.md`, 1). "Start goal…" copies its text into a goal's words, records the chat the goal came from, and tells the goal to commit it at a fixed draft path (`../client/pages/chat/document.md`, 1), which [any-project.md](any-project.md), 6.1 proposes to drop.
- **Pair is drawn, not built** ([archive/pair.md](archive/pair.md); its status): an agent with a copy, offers, and Land this.
- **`temper ctl chat start --way`** names a way whose starting task is a conversation (`ways.md`, section 4).
- **What this leaves the person:** a choice of kind before the work is talked about. A fix turns out to be a milestone; a milestone turns out to be a line. A design session can read the code through the forge, but can't run it or try a change.

## 3. The chat

### 3.1 What it is

- **`archive/pair.md`'s pair, unchanged in its mechanics:** its copy and offer refs and warm checkout (3.1), its run in conversation (3.2), its tools and their bound (3.3), its offer (3.4, with section 4 here), Land this (3.5), the open change (3.6), one change in flight (3.7) and its bounds (3.8).
- **For anything about the code:** answering how something works, trying an idea, making a change, writing a draft. Its charter, `chat`, says so, and says when to suggest an exit (4.4).
- **Its charter's words** are the stock's, or `.temper/charters/chat.md` where the repository has its own ways ([ways-charters.md](ways-charters.md), section 1). Its exits' headlines and lines reach its brief from the offered ways' files, never written into the charter.
- **It ends only when its person closes it** (section 6): its agent's `finish` parks it, as a standing role's run parks ([standing-roles.md](standing-roles.md), section 3), and never ends it.
- **One per conversation, many pieces of work:** a chat may land a change, then hand another over, then start a milestone. Each is bounded by its way's `at_most` and the policy's task bound.

### 3.2 Starting one

- **The terminal:** bare words on the launchpad, once a project is chosen. With none chosen, the launchpad does as today (`../client/tui/pages/launchpad.md`, section 7). `/new` returns to the launchpad, as today, so its prompt is the new chat's first message.
- **The web:** New starts a chat, whose page is the chat with its copy beside it (section 8).
- **`temper ctl chat start --project P --budget B "WORDS"`,** with no `--way`: the chat's recipe is `ways.toml`'s, or the stock's (section 7).
- **A design session** is a chat whose person asked for a draft. `/draft` goes.
- **`/talk` stays as it is:** a standing role's own conversation, with the role's sessions and life ([standing-roles.md](standing-roles.md), sections 3 and 6), not a chat.

### 3.3 Its documents

- **A piece of work's documents** are what it writes for itself or hands on, and the project doesn't keep: a chat's draft and notes, a goal's plan and the shapes its changes share. They are no file of the repository, so they never land, never show in its history, and never reach a pull request.
- **Kept in git, in a ref of the work's own** under temper's namespace, `refs/temper/`, on the project's home repository, beside the chat's copy and offer refs (`archive/pair.md`, 3.1). A ref outside `refs/heads/` and `refs/tags/` isn't fetched by a plain clone, and the forges don't list it among branches. Not being listed is no access control: whoever can read the repository can fetch them, so a project on a public repository publishes them as it publishes a chat's saves, and the chat's line says so.
- **Read and written as files:** the agent's workspace holds them at a path its brief names, confined to the workspace and outside what git tracks there, and the host saves them to the ref at each turn's end, as it saves the copy (`archive/pair.md`, 3.1): regular files alone, bounded in count and size as a goal's plan is ([any-project.md](any-project.md), section 5), never links. Only the host writes the ref, under a lease; a save refused keeps the last saved commit, and the agent and its person are told, as for the copy. The pane shows them beside the copy's files and diff (section 8).
- **Read by the work's children:** a goal's change reads its goal's documents read-only, at the path its brief names, at the goal's commit of them when the change starts. A correction is a new commit: changes started after it read it, and a running change hears of it as a message, as a coordinator's corrected shape reaches its changes today.
- **Handed on by an offer:** a way that takes `documents` (4.2) gets them at the offer's saved commit, as its own documents' start.
- **Kept with the work's record,** after it ends, as a goal's plan is ([any-project.md](any-project.md), 5).
- **Shown by temper:** the pane, and the work's page on the web, show each document with its saved versions and the change between two, from the ref's history. A link to a document at a commit opens it on the forge too, since forges show a file at any commit of the repository by its hash; whether both forges do so for a commit only a ref of temper's reaches, and whether a push to one fires their push events or CI, is for C2 to check; temper's own view is what a person reads either way.
- **One concept for every kind of work:** a goal's plan, today `.goal/` on its branch ([any-project.md](any-project.md), section 5), is its documents, so that no directory of temper's is ever written into a repository's tree.
- **Where the project's guide names a place for drafts,** as fabrig's `DESIGN.md` does, a draft is a file of the repository there instead, written in the copy, landed by an exit as the guide says, and cited by the work it leads to.

So a new project on the stock ways never sees a file of temper's: a chat's draft is its document, a milestone started from it reads it as its plan, and the repository's tree holds only what lands.

### 3.4 Ask temper beside it

- **Ask temper for how temper runs,** the chat for code. Ask temper keeps its scope ([ask-temper.md](ask-temper.md), section 2): no workspace, no starts.
- **Each hands over to the other, on the person's yes:** a chat asked about configuration suggests `/ask` with its question; Ask temper asked about code suggests a chat with the words. The client makes the move when the person says yes; neither agent has a tool for it, and neither moves the other's conversation.

## 4. Exits

### 4.1 Every exit is an offer

- **`deliver { way, title, body }`,** `archive/pair.md`'s delivery (3.4) with the way it's for. `way` is one of the chat's exits (section 7); left out, it is the project's landing exit (4.2), and a delivery without one where the project has none is refused.
- **Always checked:** every delivery runs the project's `deliver` hook within the agent's turn, as `archive/pair.md`, 3.4 says, on the copy with the chat's documents beside it. What it checks is the project's tooling's: a code change's tests, a doc change's links, a draft's form ([hooks.md](hooks.md)).
- **Pinned, then offered:** the host pins the offer's commit of the copy and its documents' commit in refs of the offer's own, runs the hook on exactly those, and publishes the offer only once both are pinned and the hook's receipt binds them: the commit, the base, the documents' commit, the hook's identity and its outcome. Beside them the host keeps the offer's number, its way with the revision and resolved recipe the prompt is computed from, and its words, as `archive/pair.md`, 3.4 keeps an offer. A newer offer for the same way replaces it; a replaced or retired offer's pins go, unless the work it started holds them.
- **Drawn by code,** never by the agent: "Land this?", "Hand this over?", "Start this milestone?", the prompt's line saying what the work waits for, from the way's resolved criteria (`ways.md`, 5.4), and what it may spend: the amount the person accepts.

### 4.2 What a way takes

A way's file gains `takes`, a list of what its starting task reads from an offer:

| `takes` | What the work gets |
|---|---|
| `diff` | the offered commit lands, as a change from the copy's offer ref; Land this's (`archive/pair.md`, 3.5); on a delegate exit, through the landing exit before its work starts ([land-first.md](land-first.md), 3) |
| `branch` | its branch starts at the offered commit, and catches up with the base as any branch does (`ways-recipes.md`, 3, `catch_up`) |
| `words` | the offer's title and body, as its request |
| `documents` | the chat's documents at the offer's commit of them, as its own documents' start (3.3) |

- **The stock:** `land` takes `diff`; Hand it over takes `words` and `documents`; Milestone takes `words` and `documents`.
- **An exit's kind is its recipe's, not its name's:** a way whose start is a change with `producer = "handed"` and `takes = ["diff"]` is a landing exit, the person's change (section 5); any other is a delegate exit, one taking `diff` landing first ([land-first.md](land-first.md), 3). `land` is only the stock's name for the first, reserved by nothing. A project offers at most one landing exit.
- **What combines:** `diff` alone on a landing exit, or with `words`, `documents` or both on a delegate exit ([land-first.md](land-first.md), 3); `branch` with `words` or `documents`, never with `diff`; `words` and `documents` with each other.
- **`branch`:** code copies the offered commit to the new work's branch at the accept. It is the one source a chat's refs give besides a landing exit (`archive/pair.md`, 3.1).
- **A way with no `takes`** isn't offered by a chat: scripts, roles and `temper ctl` start it directly.
- **Checked when it lands,** as a way's file is (`ways-temper-dir.md`, 6): `diff` alone only on a change with `producer = "handed"`, `branch` only on a task holding a branch, `documents` only on an agent or a gathering.

### 4.3 Accepting

- **The person accepts an offer by its number,** in the chat or on Needs you once they've left it, as `archive/pair.md`, 3.5 accepts one: `temper ctl task accept TASK OFFER --budget B --key K`, Land this's `task land` renamed.
- **One decision, fenced:** an accept is keyed, so the same key returns the same result, and an accepted offer is never accepted again. It is fenced against the chat's turn, a newer offer, a replay and a close, as Land this is (`archive/pair.md`, 3.5, step 2), and survives an engine restart as the key's record.
- **At the way the person saw:** an offer whose way the project no longer offers, or whose recipe at the project's newest revision differs from the one its prompt was computed from, is refused, naming why, and the chat offers again.
- **Code then, with no agent turn:** for a landing exit, `archive/pair.md`, 3.5's steps; for a delegate exit, it starts the way's `start` task as the chat's delegate, with what `takes` gives it, admitted as section 5 says.
- **An offer stands while its commit does:** main moving on retires nothing. The change or the work it starts meets the project's gates, CI and landing rules as any change does, and catches up with the base as they say. Only the chat's own history retires one: a newer offer for the same way replaces it, and after the chat's own change lands, its copy is replayed onto the new base, so the offers made on the old copy go (`archive/pair.md`, 3.7).

### 4.4 Suggesting an exit

- **The agent suggests one when the shape is clear,** in its words, and delivers the offer on its person's yes, or at once where the exit is plain, as a finished small change's "Land this?" is.
- **The person can ask for one** in words, and the chat's charter has its agent prepare that offer: no command names an exit (the user, 2026-12-01, of a command per exit: "do we actually need it at all?"). The chat's first line names its exits, from their headlines.

## 5. Who requests the work

- **Land this is the person's change,** rooted at them, as `archive/pair.md`, 3.5 makes it. The chat hears its repairs while it is open (`archive/pair.md`, 3.6).
- **Any other exit is the chat's delegate:** its requester is the chat, so its results and questions reach the chat, and through it the person, by the routes a chat's delegates take today (`../domain/agent/agents.md`, its opening table).
- **Admitted by an edge of its own:** an accept is the person's act, signed in as them, carried out by the host alone. No agent's tool reaches it, the chat's agent's included (`archive/pair.md`, 3.3). The edge runs from the chat to the exit's start task: `offer`'s exits are the chat's edges, as `delegates` is a task's (`ways-recipes.md`, 2), and the chat is its work's first level for the way's depth.
- **Its authority is checked live, at the accept,** against the person's project role and the project's policy, as a start of their own is; a start they couldn't make is refused, naming why.
- **Its funds:** the amount the person accepts is reserved from what they could spend on a start of their own, in the one step that admits it, and what is left at its end goes back there, as a start's does. The chat's own budget pays none of it.
- **A milestone** is made with the chat as its maker. Its offer carries the goals as the chat cut them, each one's title, words and the goals it waits for, in its documents, shown in the prompt. Accepting makes the gathering and its goals at once, each with the milestone's documents as its plan's start, and says it is whole, as a person's `milestone new`, `goal start --milestone` and `milestone whole` do ([milestones.md](milestones.md), section 6). A goal added later is another offer. Its goals' questions reach the chat (`../domain/milestones.md`, section 5). A gathering whose requester is a task is new to jig, whose gatherings are a person's or a script's today (jig's `domain/tasks/gatherings.md`).
- **Its record:** the requester's link is the record of where the work came from. A goal a person starts from a document, on the web or by `temper ctl`, keeps recording the chat it came from, as today.

## 6. Following

- **It lives until its person closes it,** as a chat does today, and wakes for its delegates' results and questions, as a chat does today.
- **It hears its work:** each event of its work (a landing, a red, a question, an answer) is a line in its timeline, and its row on the launchpad says its work's state (section 8).
- **It decides only what code lets agents decide:** where the class code computes for a question, the strictest of its way's, the path rules' and the kinds that always ask ([what-reaches-you.md](what-reaches-you.md), sections 2, 4 and 7), is `decide`, the chat answers it, by an answer bound to that question and the head it asks about, and by nothing broader. The answer is in Decided for you, "from your chat" ([what-reaches-you.md](what-reaches-you.md), section 6), where the person can overturn it, the chat open or not.
- **It suggests the rest:** a question its work's way sends to the person reaches them with the chat's suggested answer, once, inline while they're in the chat, and on Needs you while they're not. A question the chat can't take up, being closed or out of funds, goes to the person at once, without a suggestion. [answered-where-asked.md](answered-where-asked.md) revises this: the chat asks its person a question of its own, its pick recommended, and answers its work.
- **Attended:** while a terminal or a web page has the chat open.
- **Closing it ends the chat, not its work:** its live delegates go on, with their funds; their requester becomes its person, who gets their pending questions, proposals and escalations; the chat accepts nothing more and answers nothing late. Moving a requester is new to temper and jig.
- **Each wake resumes its conversation,** as a conversation resumes today (jig's `domain/engine/executors.md`, 4, *Woken again*). Standing roles' sessions, ended by code and followed by a fresh wake from the role's Now ([standing-roles.md](standing-roles.md), section 3), are one switch of the chat's, off, and no setting shows it (the user, 2026-11-29). A wake after the prompt cache has expired writes the whole context again; that cost is taken for now, and the switch is a later pass's (section 13).

## 7. In `.temper/`

```toml
# .temper/ways.toml, the stock's written out
format = 1
offer = ["land", "hand-it-over", "milestone"]   # the project's ways; those with takes are the chat's exits, in this order

[chat]
executor = { agent = "chat" }
holds = ["copy"]
conversation = true

[default]
change = "hand-it-over"
milestone = "milestone"
```

```toml
# .temper/ways/land.toml: Land this, the chat's own change
format = 1
headline = "Land"
line = "The change you made together, checked by CI, lands in main."
start = "land"
takes = ["diff"]

[tasks.land]
executor = "change"
into = "base"
producer = "handed"
gates = []                                      # no review: you were there
landing = { ci = true, up_to_date = true }

[reaches]                                       # present and empty: everything asks, as Pair's did
```

- **`[chat]`** is the chat's recipe, in a task recipe's members (`ways-recipes.md`, 2), with `holds = ["copy"]` and `conversation = true` required. Left out, it is the stock's.
- **`offer`** still lists the ways the project offers, for every start (`ways-temper-dir.md`, 1). The chat's exits are those with `takes`, in `offer`'s order; one without is started directly alone. `[default]` stays, one way per direct start command.
- **`offers`,** a task recipe's member today (`ways-recipes.md`, 2), goes: what a chat offers is `offer`.
- **The chat is no way:** `start = "pair"`, `[tasks.pair]` and the way named `pair` go; `land` is the stock's landing exit, the way Pair's `land` task was (`archive/pair.md`, section 4), its empty `[reaches]` kept. `chat start` takes no `--way`.
- **Format 1, changed in place** (the user, 2026-11-29): nothing reads way files yet.

## 8. The terminal and the web

### 8.1 The terminal

```
 One change landed today. Nothing needs you.

 Where you left off
   cowsql  Witness rejoin after an epoch handoff · talking · 18:39
   cowsql  Fix dead_backup_apply · handed over · in review
   cowsql  Read barriers · a milestone · 2 of 3 goals in · 2 answered for you
   cowsql  How the lease check works · Mon

 Needs you
   cowsql  Read barriers: serve reads on followers during a handoff? · your chat says no

❯ What do you want to do in cowsql?
 ● cowsql · Claude Sonnet 5.5 · medium                 /ask Ask temper · / commands
```

- **The launchpad's prompt starts a chat.** Its Start lists `/ask` and `/talk`; `/draft` and `/change` go.
- **Where you left off** lists chats, each with what its work is doing: talking, landing, handed over and in review, a milestone and how far it is, what it answered for you.
- **In a chat:** its first line naming its exits (4.4); its standing offers drawn as a list under the box, each with its prompt, accepted by Enter; the pane (Ctrl-o) holds the copy's files, its diff and its draft.
- **Needs you** carries the chat's suggested answer beside a question (section 6).

### 8.2 The web

- **New starts a chat;** its page is the conversation with the copy beside it, offers as buttons, and the terminal command to copy for picking it up there.
- **Work lists chats** with their work under them; a design session's page is the chat's.
- **Needs you** carries the chat's suggestion, as the terminal's does.

The frames for both are the next pass's (section 13).

## 9. The story: one door, many exits, three dials

The whole story's acts stay ([whole-story.md](whole-story.md), section 2): a person directs in the terminal, and decides and knows on the web and the phone.

- **One door:** a chat in a copy, from the terminal's launchpad or the web's New; later, the person's own coding agent through `temper ctl`, reaching the same exits (section 13).
- **Many exits:** the project's ways, each an offer the person accepts.
- **Three dials, never a rung or a profile:** how much is handed over, by the exit taken each time; how much design is kept, by the guide's words ([any-project.md](any-project.md), 3.2's rungs as names); and what reaches the person and who answers: them, their chat, or a standing role. People and paths stay the floor's.
- **Climbing** is taking bigger exits more often, and then making them the default; How work runs suggests that once it's earned.
- **Deciding is one act in two places:** an offer is a decision, made in the chat while the person is there, and on Needs you once they've left.

## 10. Upgrades

- **Nothing to convert:** no chat runs on dev.fabrig.ai (the user, 2026-11-29), so chats, their tools and their documents move to this shape with nothing kept for the old one. A design session's document stays readable as it is.
- **New stored families** (an offer's way, a gathering requested by a task) follow the upgrades rule as `archive/pair.md`, section 5's do.
- **The way files' format stays 1** (section 7).

## 11. What it changes elsewhere

| Document | Its sections | The change |
|---|---|---|
| [archive/pair.md](archive/pair.md) | 1, 2 | every chat is a pair; the inspecting chat goes |
| | 3.4 | an offer names its way (4.1) |
| | 3.5 | `task land` becomes `task accept`; another way's start (4.3) |
| | 4, 6 | the way `pair` goes for `[chat]` and `land` (section 7); handing over from a pair is section 4 here |
| [ways.md](ways.md) | 4 | a person's start is a chat, a way named at the offer; `chat start` takes no way |
| | 7.1, 7.2 | the drafter goes into the chat's charter |
| | 9 | no `pair` name |
| | 12, 14 | New's menu is the chat; moving between ways mid-work is an offer |
| [ways-recipes.md](ways-recipes.md) | 1, 2 | `takes`; `offers` goes; "what isn't a way's" loses the design session |
| | 4, 5 | the pair recipe becomes `[chat]` and `land`; the gallery's Pair entry becomes `land`, and each entry says what it takes |
| [ways-temper-dir.md](ways-temper-dir.md) | 1, 2 | `[chat]` in `ways.toml`; `offer` is the chat's exits |
| [milestones.md](milestones.md) | 3, 6, 7 | a chat as a milestone's maker, its goals cut in its offer (section 5) |
| [any-project.md](any-project.md) | 5 | a goal's plan is its documents, in a ref of its own, in `.goal/`'s place (3.3) |
| | 6.1 | the chat's draft is its document, taken by Milestone's `documents` |
| | 6.2 | Plan and schedule is a way a chat offers |
| [tui-design-session.md](tui-design-session.md) | its items | `/draft` and `/goal` go into the chat and its exits |
| [ask-temper.md](ask-temper.md) | 2, 8 | the chat's boundary, and handing over (3.4) |
| [whole-story.md](whole-story.md) | 1 to 7 | three dials in the spectrum's place (section 9); the design session's path and a chat's delegating, in the terminal and the web, are the chat's and its exits |
| [template-places.md](template-places.md) | 2, 3 | its "offer" (a template's entrance) takes another word, since an offer is the chat's |

The design documents that lag are this draft's status.

## 12. Open questions

None.

## 13. Later

- **Following's sessions** (the user, 2026-11-29: "Later we'll focus on this part specifically"): whether a chat's sessions end and restart from a Now as a standing role's do, and the knob for it.
- **A talk with a standing role holding a copy,** with the exits its grant allows, and a chat handed on to a role that keeps owning an area.
- **The frames** of both clients: the launchpad, a chat's offers, coming back to a chat that answered for you, and Needs you with a suggestion.
- **Documents published to the forge,** where a project wants them seen there: a way publishing a document, one way, as an issue or a comment on the landing's pull request, at moments it names (an offer accepted, a goal ended), marked as written by temper and linking its commit. The ref stays the source, and what people write on the forge reaches the work as words. Starting work from an issue, which [any-project.md](any-project.md) leaves for later too (sections 6 and 11), would copy its body into the work's documents at the start.
- **Exits from the person's own coding agent:** offers made through `temper ctl` from a checkout on the person's machine.
