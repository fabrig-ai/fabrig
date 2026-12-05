# Describe a way in a chat

Draft, 2026-12-05, from a chat with the user (task 35443). How work runs
offers "Describe a way" and, on each way, "Change", and both open Ask
temper, which can write neither: it has no copy of the repository and
its instructions say that nothing it does writes a way's files. A
person who describes a way ends with its text in Ask temper's document
and no step that takes it into `.temper/`. This draft sends both acts to
a chat in its own copy, which writes the files, checks them, shows the
person the way as How work runs draws it, in the browser and the
terminal, and offers the change to land.

## 1. In one page

- **How work runs opens a chat** (3): "Describe a way" and "Change" open
  `NewChat` with words in its composer, as "Change" opens Ask temper's
  today; Ask temper keeps no act among the ways (the user, 2026-12-05).
- **The chat writes the way** (4): its charter gains a paragraph on
  `.temper/`, and a read tool, `read_ways`, says how work runs now,
  judges the copy's `.temper/` as 5 does, and gives the stock's files a
  copy lacks, whole, as `temper ctl way copy` writes them.
- **A way drawn from a copy** (5): a view address, `way NAME tN`, the way
  NAME as chat N's copy holds it, judged as the check before landing
  would judge it; and `way NAME`, the way as it runs now.
- **Drawn as How work runs draws it** (6): the browser draws a `way` view
  with How work runs' ways rail; the TUI prints it as it prints a path.
- **Ask temper** (7) sends a person who wants a way to the chat.
- **Unchanged:** How work runs' batch, its gallery's "Add", "Remove",
  "Move earlier" and the change `WriteWays` writes
  (`../client/pages/settings-workflow.md`, 1); the check before landing
  and the owners' sign-off (`../domain/forge/temper-dir.md`, 4 and 5);
  the `path`, `proposal`, `charter`, `rule` and `roles` views
  (`../client/pages/chat/conversation.md`, 3); a chat's copy, its exits
  and its offers (`../domain/copies/README.md`); `.temper/`, all or
  nothing ([ways.md](ways.md)).

## 2. What is wrong today

- **Seen,** by reading, 2026-12-05: "Describe a way" is a link to
  `Ask { project }` (`temper-client-view-setup`'s `pages/ways_edit.rs`).
  Ask temper's runs have no workspace and one act, `propose_settings`
  (`../domain/agent/ask-temper.md`), and a way is no setting: it is a
  file of the home repository's `.temper/`, landed by a change
  (`../protocol/way-gallery.md`, 3). Ask temper's instructions say so:
  "Propose a way as its files whole, in the document; nothing you do
  writes them." (`temper-engine-service-stock`'s `stock/ask.txt`). The
  person is left to copy the text into a change by hand.
- **"Change" asks for what can't be done:** it opens Ask temper's
  composer with "Help me change the NAME way. Show its whole edited file
  in this chat's document and propose a change of its own."
  (`temper-client-view-words`' `CatalogueAsk`), the act its instructions
  forbid.
- **Nothing draws a way that hasn't landed:** a chat's views draw what is
  stored. `path` draws the path of what landed, and `way NAME` was
  retired with the stock ways (`../protocol/configuration/settings.md`,
  8). The batch's read `WaysBatch` draws files that haven't landed
  (`../domain/forge/temper-dir.md`, 4.1), but only How work runs sends
  it, from its own edits.
- **A chat can't write a first `.temper/` alone:** a project's way never
  runs the stock's words, so each charter its recipes name needs a file
  (`../protocol/way-file.md`, 9). A project on the stock ways that adds
  one of its own writes the stock ways' files and their charters' whole,
  which `temper ctl way copy` does (`../client/ctl/ways.md`, 3); a chat
  has no `temper ctl` and no read of the deployment's charters' texts.

## 3. How work runs opens a chat

- **Your own:** the line becomes "Describe how you want a kind of work to
  run. A chat in its own copy of REPOSITORY writes its files, shows you
  the way, and offers the change for you to land.", REPOSITORY the
  project's home repository. "Describe a way" opens `NewChat`
  (`../client/pages/chat/README.md`, 2) with its composer holding "Help
  me add a way of working to .temper/, and show it to me before it
  lands. Here is how I want work to run: ", focused at its end. It sends
  nothing: the person finishes the words and sends them.
- **Change** opens `NewChat` with "Help me change the NAME way in
  .temper/. Show it to me as it runs now and as you change it.", NAME the
  way's name, and sends nothing, as it does today.
- **Held as Change holds Ask temper's words:** the domain holds the words
  and the project until `NewChat` opens for that project, then writes
  them into its composer, the `Chats` state `NewChat` and Ask temper
  share (`../client/pages/chat/README.md`, 2), as it does with
  `ask_with` for Ask temper's (`temper-client-domain-pages`' `pages.rs`);
  another page opening first drops them. Words already in the composer
  are replaced, as Ask temper's are.
- **Offered where a chat can start:** both acts where the project has a
  home repository, as `NewChat` reads it; Change also where the page's
  edits are, `may_change` and a known `written_default`, as today. Ask
  temper's template in `me` no longer decides either.
- **"+ A rule" stays Ask temper's:** Rules by path's link
  (`../client/pages/settings-workflow.md`, 1) still opens Ask temper,
  since a rule changes by a settings proposal, and a chat's charter
  holds the read and message families alone
  (`../domain/agent/declarations.md`, 1), so it proposes no setting.
- **After it lands** the `ways` watch moves and How work runs lists the
  way as any other: nothing new on the page.
- **The terminal:** the TUI has no How work runs page
  (`../client/tui/pages/README.md`); a person starts the same chat from
  its launchpad and asks. The terminal shell's How work runs, the line
  client, prints the same acts, as it prints the page's others.

## 4. The chat writes the way

- **Its words:** the stock `chat` charter
  (`temper-engine-service-stock`'s `charters/chat.md`) gains a paragraph:
  how work runs here is files in `.temper/`; `read_ways` says how it
  runs now; to add or change a way, read `way-file` and `way-gallery`
  with `read_docs`, write the files in the copy, `save`, then call
  `read_ways` with `copy` and mend what it finds, `take` giving a stock
  file the copy needs; show the person each way added or changed as a
  `view` block, `way NAME tN`, N the chat's task, beside `way NAME` for
  how it runs now; then suggest the project's landing exit. A project's
  own `.temper/charters/chat.md` keeps its words, so `read_ways`' whole
  form on the `host-tools` page says the same.
- **`read_ways`,** a tool of the read family, beside `read_task`,
  `read_forge`, `read_issues` and `read_ci`
  (`../domain/agent/declarations.md`, 1), so declared, by the one rule,
  to every run whose charter names that family and whose authority
  holds it: the chat's, the coder's, the reviewer's and the goal's (10).
  It takes a `what`, as the forge's reads do
  (`../domain/agent/tools-forge.md`, 1):
  - *`ways`,* how work runs now, rendered as Ask temper's `see ways`
    renders it (`../domain/agent/ask-temper.md`, 1): the project's
    landing path and each way of its `offer`, in order, its name,
    headline, line and path, a stop a line; then the chat's exits, and
    the gallery's entries by name, kind and line, a held one with what
    it needs. These are the `ways` read's rows
    (`../client/forge/records.md`, 13), so the run says what How work
    runs draws.
  - *`copy`,* the run's copy at its saved head, judged as 5 judges it:
    the commit judged; each way of the copy's `offer`, its path or its
    faults; the tree's other faults, at most 16, with the count past
    them; the exits the copy leaves; and each file the judgement
    composed from the stock because the copy lacks it, by path, which
    the copy must hold before it lands. It reads what was saved, so a
    run `save`s first (10); the answer names the commit judged, which
    the run compares with its last save's.
  - *`take`,* with `name`: for a way of the gallery, the files `temper
    ctl way copy NAME` writes that the copy lacks, each whole under its
    path (`../client/ctl/ways.md`, 3); for a charter of the deployment,
    its file as `charter copy` writes it
    (`../client/ctl/tools-reads.md`, 1). Paged with `from`, as
    `read_docs` pages. The run writes them with its own file tools:
    nothing but the run writes the copy.
  - *refused,* writing nothing: `copy` or `take` from a run whose task
    holds no live copy, "read_ways: this task holds no copy"; a name the
    gallery and the deployment lack, in `way copy`'s words; a project
    with no home, or a home not read yet, in `WaysBatch`'s words
    (`../domain/forge/temper-dir.md`, 4.1).
- **It lands as any chat's work:** the person accepts the landing exit's
  offer; the check before landing judges the tree, and the owners sign
  where `temper_dir_sign_off` holds (`../domain/forge/temper-dir.md`, 4
  and 5). Nothing here skips them.

## 5. A way drawn from a copy

- **The addresses,** beside `../client/pages/chat/conversation.md`, 3's:
  `way NAME tN`, the way NAME as chat N's copy holds it, and `way NAME`,
  the project's offered way NAME as it runs now. As `proposal tN/K`
  names its task, the address names whose copy, so equal addresses share
  one read whatever page shows them, and the agent writes its own task's
  number, which its brief gives.
- **Who reads it:** as any view, in the project's scope by a party with
  a role there (`../client/forge/records.md`, 13); and for `tN`, a
  reader who may read chat N, as a copy's changes are read
  (`../domain/copies/changes.md`, 6), anyone else refused with no forge
  read made.
- **The tree:** the copy's head as its record keeps it when the read
  begins (`../domain/copies/changes.md`, 2), its `.temper/` read whole
  as a landing tip's is (`../domain/forge/temper-dir.md`, 2), pinned to
  that commit, and kept by commit in the forge's working set, never
  stored, as the check before landing keeps its trees
  (`../domain/forge/temper-dir.md`, 4).
- **Judged once, for every reader:** laid on the home's last good
  revision, against the deployment's charters as the root last gave
  them, as the check judges a change's head
  (`../domain/forge/temper-dir.md`, 4, *Laid on the tree below*); and
  composed first as a batch is, the stock's files where the copy's
  `offer` takes a stock way and lacks them
  (`../domain/forge/temper-dir.md`, 4.1), so that a copy that holds its
  new way but not yet the stock's files still draws, and `read_ways`
  names what was composed. The view, `read_ways`' `copy`, `WaysBatch`
  and the check share one judgement.
- **Its answer,** the `View`'s `way`, a `WayView`
  (`../client/forge/records.md`, 13): `name`; `line`, the way's file's;
  `path`, derived as an offered way's is
  (`../domain/forge/change/branch-path.md`, 2.1); and `current`, true
  for `way NAME`, and for `way NAME tN` where the copy's path equals the
  one the project runs. Or `not_drawn`, its words within their 512
  bytes: the way's first faults, `PATH:LINE: why`, then "and K more";
  "chat N's copy offers no way NAME; its ways: …" where the copy's
  `offer` doesn't name it; "task N holds no copy" where N never held
  one; for a closed chat, 10's words; "PROJECT offers no way NAME" for
  `way NAME`.
- **Read again:** as any view, when the session's `settings` watch names
  a newer revision; and, for an address naming the page's own chat, each
  time the copy's watch names a new head
  (`../client/tui/pages/copy.md`, 2, *Its copy*), the latest read's
  answer standing, as the changes pane reads (`../client/tui/pages/copy.md`,
  10). An address naming another chat is read as other views are.
- **No new record:** the `View`'s `way` variant, declared and sent by
  nothing since the stock ways retired
  (`../protocol/configuration/settings.md`, 8), carries the answer, and
  addresses are text.

## 6. Drawn as How work runs draws it

- **The browser:** a `way` view is drawn as How work runs draws its
  selected way (`../client/pages/settings-workflow.md`, 1, *The rows*):
  its name, then " · as it runs now" where `current` holds and " · not
  landed yet" otherwise; its line; then the ways rail
  (`../client/web/look-settings.md`, 1), alone in its row: its stops'
  cards on hover, focus and touch, its key under it, its run animated,
  its stop list where its words crowd, and its stop list alone on a
  phone. It is the function How work runs calls,
  `temper-client-view-parts`' `ways::rail`, never a second drawing.
  Today the chat's view draws nothing for this variant.
- **The terminal:** the TUI prints it where it prints a view
  (`../client/tui/pages/chat.md`, 1, *a view*): its name and words as
  the browser's heading, its line, then its path a stop a paragraph,
  each its mark, as `view::printed` prints a path; the TUI has no How
  work runs page, so its path print is its drawing of a way. The line
  client prints the rail's stop list, as it prints How work runs'.
- **Its look** is the look request's to settle after landing (10).

## 7. Ask temper

- **Its instructions** (`../domain/agent/ask-temper.md`, *Its
  instructions*): the *Configuring* line on a project's own ways keeps
  what a way is and the two help pages, and in place of "Propose a way as
  its files whole, in the document; nothing you do writes them." says
  that a chat in its own copy writes a way, from How work runs' "Describe
  a way" or a way's "Change", within `ask.txt`'s 10,240 bytes.
- **The gallery's page** (`../protocol/way-gallery.md`, 3) says the
  same where it says how Ask temper proposes a way.

## 8. Upgrades

- **Nothing stored and no new record** (5): the client wire's `View`
  keeps its layout. A client from before draws a `way` view as nothing
  until it reloads, as it does today; an engine from before refuses `way
  NAME tN` as an address it doesn't serve, and the chat says the view
  couldn't be drawn.
- **`read_ways`** is a new host tool, declared and decided as the others
  are (`../domain/agent/tools.md`, 8). Declaring it moves the host
  tools' contract by one version; as with `read_models`, no earlier
  version declares it, so no kept declaration needs an adapter, and a
  run started under an earlier version is never declared it
  (`../domain/agent/declarations.md`, 4).
- **A project's own chat charter** keeps its words (4); the tool's
  declaration carries what a run needs.
- **dev.fabrig.ai** needs no step.

## 9. Testing

Focused and fuzzy while it is built; the walk after landing.

- **One judgement** (5): a table of trees, each judged by the view, by
  `read_ways`' `copy`, by `WaysBatch` given the same files and by the
  check before landing, the same faults and paths from each.
- **The view,** rows of the engine's domain world over the fake forge: a
  copy whose head adds a way, drawn; one with a fault, `not_drawn`
  naming it; one lacking the stock's files, drawn, and `read_ways`
  naming them; a reader who may not read the chat, refused with no
  forge read; a closed chat; `way NAME` as it runs now; a second read at
  the same head making no forge read.
- **`read_ways`,** each form's answer and refusal as rows of
  `temper-engine-smith`'s table; `take`'s files equal to what `temper
  ctl way copy` writes for the same entry; its declaration within 1,024
  bytes, and each stock role's offer within its bound
  (`../domain/agent/declarations.md`, 3).
- **The page** (`temper-client-view`'s How work runs tests): "Describe a
  way" and "Change" drawn with a home repository and absent without,
  whatever Ask temper's template; each opening `NewChat` with its words,
  unsent.
- **The chat page:** a `way NAME tN` naming the page's chat read again
  when its copy's head moves, and one naming another chat not.
- **The drawing:** the view tree of a `way` view holds How work runs'
  rail and its stop list; the TUI's print of one, a golden.
- **The stock:** `chat.md` and `ask.txt` within their bounds, as the
  stock's tests hold them.
- **After landing,** a walk on a box: How work runs, "Describe a way",
  a chat that writes a way, draws it in its reply, and offers `land`;
  accepted and landed, How work runs lists it.

## 10. Open questions

- **A closed chat's way:** its copy is deleted as it closes
  (`../domain/copies/README.md`, 2), so `way NAME tN` in its transcript
  can't be drawn. Recommended: `not_drawn`, "chat N is closed; How work
  runs shows what landed", over drawing the landed way in its place,
  which would show a way the chat may never have written.
- **A tool of its own** (4): every run naming the read family is
  declared it, since every family follows one rule
  (`../domain/agent/declarations.md`, 1), so the coder's, the reviewer's
  and the goal's requests carry it too, though only a chat holds a copy.
  Recommended: a tool of its own, its short form small, the offers'
  bounds measured; rather than a `what` of `read_forge`, whose
  declaration was split from the others to stay within 1,024 bytes
  (`../domain/agent/tools-forge.md`, 1).
- **Saving before judging:** recommended, the run calls `save` and then
  `read_ways`, one act a tool, the answer naming the commit judged;
  rather than `read_ways` saving the copy itself.
- **A change's branch too:** a goal's producer that changes `.temper/`
  could judge its change's branch as a chat judges its copy.
  Recommended: later, once a goal's work asks for it; this draft serves
  the chat alone.
- **The rail in a reply:** How work runs' rail is 720 px wide, a chat's
  column often narrower. Recommended: scaled to the column, keeping its
  proportions, as the `path` view's scene is under 720
  (`../client/pages/chat/conversation.md`, 3, *Its layout*), and its
  stop list on a phone; the look request after landing settles it.
- **The words in `NewChat`'s composer** (3): recommended, the lead
  sentence the person finishes, as "Change" does; or an empty composer
  with a line above it, which tells the agent less.
- **The TUI's way in:** recommended, none of its own: its launchpad
  starts the chat; a `/way` command later if the user wants one.
