# Talking with a role

## 1. Talking with a role

Illustrative (`tui/whole-story/role.html`, at 80 by 24, the role's
choices under the box):

```
Porter · a standing role · owns vsr-rs · this week 49 of 60
Status, 06:58: Two landings behind; porting the witness catch-up check

❯ Why two behind? I thought a port took twenty minutes.

✦ It does. The second waits on purpose: vsr's handoff fix touches the same
  three functions, and porting both together saves a port and a check.

❯ Fine. From now on, port likely() and unlikely() as plain conditions.

✦ That's a rule for every port, so it goes in my rules, not my Now. Add it
  to my rules?

  1. Yes, add it — it applies from my next run
  2. Just for this port
  3. Tell it something else
─────────────────────────── talking with Porter · 7% context ──
❯
────────────────────────────────────────────────────────────────────────────────
❯ 1. Yes, add it  it applies from my next run
  2. Just for this port
  3. Tell it something else
```

- **What it is:** the root at `Talk { project, task }`
  (`../../pages/talk.md`): the role's chat page in its talk,
  `pages().chat()` with `Chat::talk()`, drawn as a chat is (`chat.md`,
  section 1) but for what this section says (`../../../draft/surfaces.md`,
  11.3).
- **Opening one:** `/talk` on the launchpad (`README.md`, section 2,
  *`/talk`*): the root goes to the role's `Talk`, followed as a chat
  opened from Chats is (`../host.md`, 1, *Its pages*). The talk itself
  opens with the person's first words (jig's `domain/tasks/standing.md`,
  5.6); one of theirs still open, from a terminal closed without leaving,
  goes on.
- **A chat's layout** (the user's request of 2026-12-05: "the standing
  role chat still has the "old" layout, with the box at the top"): no
  framed top and no region `tui-top`, the conversation from the screen's
  first row, as the look request `tui-chat-title-below` (2026-11-08)
  laid out a chat (`chat.md`, 1, *The rule above the box*).
- **The rule above the box** names the talk, as a chat's names its chat,
  aligned to its end (`tui-rule-title`): "talking with " (`tui-hint`),
  NAME (`tui-name`), NAME the role's (`Talking::name`), or "role TN"
  before its task is read. Then " · " (`tui-faint`) and the role's
  context figure (`tui-hint`) when present, read from the recorded turn
  as for a chat (`chat.md`, 1, *The context figure*). NAME is cut as a
  chat's title is, to at most 20 characters. The figure and its
  separator go first where the window is narrow; then skein leaves out
  what still does not fit, whole. No place or project: the quiet line
  names the project.
- **The head,** the conversation's first block, as a chat's request
  heads its conversation (`chat.md`, 1, *The conversation*): drawn
  wherever the window holds the talk's start, a blank row between it and
  the first entry (`tui-spaced`), scrolling up with the rest; two rows,
  each cut at a word with "…" to the conversation's width, with no glyph:
  - *its line:* NAME (`tui-name`), then in `tui-hint` " · a standing
    role"; " · owns A, B", the areas it holds (`team::areas`;
    `../../pages/talk.md`, 3), in the areas' order, joined by ", ", while it
    holds any; " · PROJECT's triager" while it is the project's triager;
    and " · this week S of B" (`Talking::spend`, as Team's row says it,
    unscaled), or " · this period S of B" where the project's period is no
    week (`team::weekly`), while its budget is read. A part not read yet is
    left out.
  - *its status,* dim (the user's word of 2026-12-05: a role's Now is
    its status wherever a person reads it): "Status, HH:MM: " and its
    Now's headline, its first line (jig's `domain/tasks/standing.md`, 6,
    *Its headline*), in `tui-hint`, HH:MM the note's `changed` as Team's
    kicker says the time (`../../pages/team.md`, 1, *A role's card*), or
    "Status: " while no time is read; left out while none is read. A
    headline is one row at most where the window holds 80 characters
    after the prefix; a Now written before headlines, whose first line
    may be a paragraph, is cut at a word with "…" to the one row as any
    head row is, never wrapped. Read again as the role writes it, so a
    Now written in the talk shows there, in the head's place, the one
    block of a talk that changes once drawn.
- **The conversation,** as a chat's (`chat.md`, 1, *The conversation*), of
  the person's open talk alone: the thread's lines after its opening
  (`Talking::from`), or every line read while the talk is open and its
  opening is not among them; while no talk of theirs is open, none of the
  role's earlier activity, only words being sent. What the role
  delegated shows as a chat's does, its start and end lines in the talk
  and its waiting row above the box (`chat.md`, 1, *a delegate's start
  and end*; `waiting.md`), and never after the talk's last line.
  - *A status written* (the user's request of 2026-12-05: "there should
    be a one-line summary of that"): each `NowWritten` in its place
    among the lines, a quiet row of one line, never the role's words:
    "↻ Updated its status: " and its `line`, the headline, all in
    `tui-hint`, with no "✦" (which marks what the role says to the
    person), cut at a word with "…" to the conversation's width, never
    wrapped; a line written before headlines, up to 512 bytes, is cut
    the same. With every call shown (`every-call.md`, 1,
    Ctrl-t), the row stays and the run's `note` call that wrote the Now
    shows whole, its body among it.
- **The role's choices,** as an Ask temper chat's (`design-session.md`,
  section 1, *A reply's choices*), on every talk: a reply ending in a
  numbered list whose last item is "Tell it something else" stands as a
  prompt under the box, its first choice active, taken by Enter or its
  number, set aside by its last choice, Esc or other words. So the role's
  "Add it to my rules?", asked as its charter has it
  (`../../../domain/agent/standing.md`, section 7).
- **A proposal in place** (`../../../draft/surfaces.md`, 11.3: "a proposal an
  owner accepts in place"): while a card of the talk (`Chat::cards`) is a
  proposal the person may accept, its document offering them
  `ActKind::Accept`, the box is empty, no other list stands and the person
  has not set it aside, a prompt under the box, as the chat's question
  stands (`chat.md`, section 2): its head the card's line
  (`shared::proposal_line`), then "1. Accept it" and "2. Not now".
  - *Accept it:* the root's `Act::Decide { object, revision, act:
    Accept }` then `Act::Confirm` for the confirmation it raises, so that
    the role takes the rule at its next run (`../../pages/talk.md`, 1, *A
    proposal accepted in place*); a refusal is drawn under the box in the
    view's words, and the prompt goes once the card leaves the talk.
  - *Not now,* Esc or words typed: `Tui` keeps the card's object as set
    aside, and the prompt stands again only for another card; the card
    stays a card of the conversation (`chat.md`, 1, *a card*) and a need
    in Needs you.
  - The role's choices win over it while they stand, and it over nothing
    else: a list a command opens stands in its place.
- **The box,** "Message": its placeholder, while the person's talk is
  open, "Reply, or ← to leave. NAME updates its status when you go."; while
  none is, "Talk to NAME, or ← to go back.". Enter sends its words as
  the talk's (`../../pages/talk.md`, 1, *Its words are talk*); a refusal,
  such as "talking with PARTY" while another person talks, is drawn under
  the box in the view's words, as a chat's send's.
- **Leaving:** Left at the box's start (`README.md`, section 1, *← at
  its start*), Ctrl-b on an empty box (`keys.md`, 1, *Ctrl-b on a
  chat's empty box*), or `/exit` sent whole, goes to the launchpad, `Went(Home { project })`, the talk's
  project, which leaves the talk (`../../pages/talk.md`, 1, *Leaving the
  page leaves the talk*); with a talk of the person's open, the notice
  (`README.md`, section 1, *The notice*) says "Left NAME after 9 min ·
  0.60. It updates its status.", its length from the talk's `opened` to the
  leaving, in whole minutes, at least 1, and its cost (`Talking::cost`) as
  the quiet line says it, ", COST" left out while unknown; with none open,
  no notice. `/new` leaves the talk for the blank New chat composer,
  with no notice. `/quit` and Ctrl+C close the TUI, and the talk lapses
  (`../../pages/talk.md`, 4). The box's words not sent stay with the
  talk (`README.md`, section 1, *Its words kept*).
- **Esc** closes a list, or sets the role's choices or a card aside, as
  above, and stops nothing: a talk has no stop (`../../pages/talk.md`,
  1, *Not a chat's*). It leaves no talk (the user's word of
  2026-11-27).
- **The quiet line** (`README.md`, section 1, *The quiet line*):
  - *at its left,* "●" and the link's state first, Live included, as on
    every screen (`README.md`, *The link's state*), then " · ", the
    project's name, " · " and NAME (`tui-hint`);
  - *at its right,* while the person's talk is open, "this session 9 min"
    and, while its cost is known, " · 0.60" (`tui-hint`), its length as
    leaving words it and its cost as Team's sessions say a cost
    (`../../pages/team.md`, 1, *Its sessions*); then the project's count of
    what needs the person, as a chat's.

  Illustrative: ` ● Live · vsr-rs · Porter      this session 9 min · 0.60 · 2 need you`.
- **Its commands** (`README.md`, section 2, *Offered*): `/new`, "Start
  a new chat", `/waiting` while it has a delegate (`waiting.md`, 2),
  `/web`, in front of a running box with a live link `/sign-in`
  (`../box-web.md`, 1), `/theme`, `/help` and `/quit`, and `/exit` whole to
  leave; none of a chat's own, and no `/chats` or `/tell` (the user's
  request of 2026-12-05). `/web` opens the role's card on Team,
  `Team { project, role: Some(TASK) }` (`../../pages/team.md`, 1), where its
  sessions, earlier talks among them, are read.
- **Where it departs from its mockup** (`tui/whole-story/role.html`;
  `../../../draft/surfaces.md`, 13), each for a reason:
  - "this period S of B" where the project's period is no week, the
    mockup's "this week" being a weekly period's;
  - the quiet line's left names no model and effort: a role's runs take
    its charter's models (`../../../domain/agent/standing.md`, section 2),
    which no picker of the person's changes;
  - the role asks "Add it to my rules?", its own words, where the mockup
    has "Add it to Porter's rules?"; and its choices stand under the box
    as well as in its reply, as an Ask temper chat's do;
  - "Yes, add it" has the role start a change of its charter's file,
    which its person reviews and lands as any change, where the mockup's
    one answer adds the rule: a role proposes no settings, so a talk
    holds no proposal of its rules to accept in place
    (`../../../domain/agent/standing.md`, sections 5 and 7).
