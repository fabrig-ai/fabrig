# one-door: notes

The reasons behind [one-door.md](one-door.md).

## 1. The way in

Ranked on 2026-11-29, before the user's yes:

1. **One door, with ways as exits:** the pick. Talking comes before choosing, and a design is written with the code in reach.
2. **One way in per way** (the frames the terminal's and the web's designers drew on 2026-11-26: `/pair`, `/hand-it-over`, `/milestone`, `/draft`, `/ask`): explicit, and a hand-over costs no agent turn, but the person chooses the work's size before talking about it, and design stays apart from the code.
3. **One door, with shortcuts that start a way from words:** saves one cheap turn and adds a concept. Direct starts stay for scripts, roles and `temper ctl`, where they cost nothing to keep.
4. **A router guessing the way from the words:** magic, a wrong guess costs, and it goes against "no magic" ([ways.md](ways.md), its opening).

## 2. Offers, not tools

- **Pair's rule carried over:** "the agent is not given the tools to land, so there's nothing to refuse" ([archive/pair.md](archive/pair.md), its opening). An agent that can start a milestone can start one nobody asked for; an offer can't.
- **One gesture:** a person learns "accept an offer" once, for every way, a project's own among them.
- **One payload:** the copy already holds whatever the conversation made, a diff or a draft, and `deliver` already checks it, so no new kind of record carries what one way hands another.

## 3. The chat as requester

- **The routes exist:** a chat's delegates' results and questions reach it today (`../domain/agent/agents.md`, its opening table), and a goal a chat calls asks the chat. A goal a person starts from a design session's document asks the person, the chat's link being only where it came from.
- **What it knows:** the chat heard the person; a goal's coordinator answers from the design, and what the design leaves out the chat may still know.

## 4. The ladders the drafts hold

On 2026-11-29 the drafts held five, on different axes: [whole-story.md](whole-story.md), section 3's steps (Pair, Team, Stock, At scale, standing roles); the try's rungs, Pair as rung 0 and Review as rung 1 (branch `draft/trying-temper`); using temper's one ladder of bigger hand-overs, with people and paths as dimensions (branch `draft/using-temper`); [any-project.md](any-project.md), 3.2's four design rungs, which nothing stores; and its section 7's ladder of plugging in. None is stored as one value: whole-story.md's steps are "derived, never a profile", and any-project.md's rungs are "no setting". Section 9's three dials name the axes once.

## 5. Following

The first pass offered three levels: hearing, suggesting and answering. The user took all three for the stock, and sessions as they are: each wake resumes, with standing roles' fresh start from a Now off (the user, 2026-11-29). A wake after the cache expired costs about twenty of a warm one ([standing-roles.md](standing-roles.md), section 3), which the later pass on following weighs.

## 6. Where a work's documents live

The user, 2026-11-29: "too many .<something>", and "I'm starting to feel a bit unconfortable about using the git repo for all this", asking for a middle ground "between 'have it on temper side' and 'have it in regular git, showing up in the history and possibly in the user face'", such as git refs. Ranked:

1. **A ref of the work's own, under `refs/temper/`:** the pick. In git and on the forge, durable and versioned, read and written as files, but on no branch, in no history and in no pull request.
2. **Directories in the tree, `.goal/` and `.chat/`:** simple for agents, but they reach the branch's history and its pull request, and are taken out before landing.
3. **Under `.temper/`:** one namespace, but `.temper/` is the project's method, read whole and guarded (`ways-temper-dir.md`, sections 1 and 6), and what temper doesn't read leaves it.
4. **temper's store,** as a design session's document is today: off git, so agents need tools of their own to read and write it, and the forge holds none of it.

Git notes were weighed and left: they annotate commits, while documents belong to a piece of work.

## 7. Forge issues for documents

The user, 2026-11-29: "another possibility would be use forge issues for these documents that need to cross tasks (e.g. the body of an issue). That would make them more 'visible', but maybe it comes with its own complications (versioning? fetch?)". Assessed, and left as a later published view ([one-door.md](one-door.md), section 13), with the ref as the source:

- **No version to pin:** an offer names an exact commit, and a work reads its documents as they were when it started. An issue's body has no immutable version: GitHub keeps its edits behind its GraphQL API and Forgejo as a content history of its own, neither a hash a record can hold.
- **One body, not files:** a goal's plan may be several documents, and an agent's tools work on files. An issue needs a layer that fetches its body into files at a turn's start and writes it back at the end, with nothing like a ref's lease against a person editing the issue meanwhile: the last write wins.
- **Bounded:** GitHub caps an issue's body at 65,536 characters; a design here may run to 64 KB, and a work's documents together past it.
- **Side effects in the project's tracker:** an issue for every goal's plan fills a list that belongs to the project's people, and sets off whatever automation the project runs on new issues: labellers, triage bots, templates, closers. A ref sets off nothing.
- **Forge by forge:** issues can be turned off on a repository, need a write grant of their own, count against the forge's API limits, and differ between Forgejo and GitHub. A ref is git, the same on both, fetched by the plumbing that already fetches the copy.
- **What issues do well, kept:** being seen and discussed where a project's people already are. A start from an issue copies its body in ([any-project.md](any-project.md), section 6), and a published view writes a document out ([one-door.md](one-door.md), section 13). Between the two, the ref is what the work reads.

## 8. The review

One round, on Codex, on 2026-11-29, of the draft at `1772c765ff`: fifteen findings, taken as follows.

| Finding | Taken as, in the draft's sections |
|---|---|
| An accept had no admission edge, and its funds were the caller's | 5: an edge of the accept's own, the host's alone; authority checked live; funds reserved from the person's |
| An offer didn't pin the way it showed, and accepts could race | 4.1: pins and a receipt; 4.3: keyed and fenced, refused at a changed recipe |
| Refs held no independent pins, and their writer and reach were unsaid | 3.3: the host alone, under a lease, bounded regular files, readable by whoever reads the repository; 4.1: an offer's own pins |
| Closing would cancel the chat's live work | 3.1: its agent's `finish` parks it; 6: a close moves its live work's requester to the person |
| A milestone made by a chat had no one to start its goals | 5: its goals cut in the offer, made and said whole at the accept |
| `decide` alone was too broad | 6: the strictest class code computes, an answer bound to the question, overturned in Decided for you |
| `land` was a name, not a kind | 4.2: a landing exit by its recipe, what combines, `branch`'s copy |
| A goal's changes couldn't read a plan held in a ref | 3.3: read-only at the goal's commit, corrections as new commits |
| `offer` changed meaning, and stock Land lost Pair's empty `[reaches]` | 7: `offer` keeps its meaning, exits are its ways with `takes`; `[reaches]` kept |
| Ask temper has no project to answer without | 3.2: no project, the launchpad as today; 3.4: the move between doors is the client's, on the person's yes |
| whole-story.md's later sections, `/talk` and the local agent | 11's row to 7; 3.2's `/talk`; 9 and 13: the local agent later |
| Citations claimed more than their sections say | 2, 4.1, 13 |
| The status named missing code, not design | the status, by design document and section |
| Intermediate landings left a person without exits | the execution: tools kept until C3, close in C3, C5 and C6 after the goals they draw |
| Forge behaviour assumed | C2 checks it on both forges; temper's own view either way |
