# To begin on Home

This page describes the To begin card, its steps and the navigation shown with it
on a project's [Home](home.md).

## 1. To begin

  **To begin,** on a project's Home while a step is left and the person
  has not skipped it on that project, a project the welcome made or any
  other, the playground's as any: nothing records which project the
  welcome made. The skip belongs to the project. Its repository step
  reads the current rows, the client's kept requests and, during this visit,
  the outcome Ready brought to Home. While it shows:
  - *The intro:* the kicker; the headline "PROJECT is ready.", never a
    count, since nothing in To begin is owed; the lede, "Your agents run
    on your ACCOUNT, and Forgejo on this machine." (ACCOUNT the kind of
    the first usable account of the person's, as Ready's model line
    chooses it: "ChatGPT plan", "Claude subscription", and with a key
    "Your agents run on an API key"), ", and FORGE holds your code."
    for another connected forge, each half left out with no such fact.
  - *More accounts:* after the lede, on its line where it fits and under
    it on a phone, a link to `Accounts` naming what the person does not
    hold yet: "Add Claude or another plan" with a ChatGPT plan alone,
    "Add ChatGPT or another plan" with a Claude subscription alone, "Add
    another account" with both or with a key, and with no usable account
    at all. Its words offer other providers and models and promise no
    capacity, since a limited task waits for its own account (jig's
    `domain/accounts-uses.md`, 1.3).
  - *The card:* a region named "To begin", its head holding the level-2
    heading "To begin", the tag "Optional" and, at its right, the button
    "Skip"; under them a line by what is left: "Three steps left. Skip
    them if you like; New chat and How work runs stay in the rail.";
    "Two steps left. Skip them if you like; New chat and How work runs
    stay in the rail."; or "One step left. Skip it if you like; it stays
    in the rail.". Then one row a step in this order, a done step
    keeping its place: its number or a green tick (the line client says
    them in words); its level-3 title and line; and, while left, its act.
    Done, the title is muted and regular.
    1. The repository, in the first state that holds: adopted (a row's
       `repositories` names the project), done, "ORG/NAME is in PROJECT",
       "temper can change its code now.", with no claim that CI passed, since
       the forge rows supply no check result; ORG/NAME the project's first
       adopted (`../view-navigation.md`, 1), one line on a laptop; with the rows' copies all in,
       done, "acme/widget is in Widget", or "acme/widget, acme/other are in
       Widget", its line "temper can change its code now, on your Forgejo;
       nothing goes back where it was copied from.", or "temper can change
       their code now, … where they were copied from."; while a row's `makings` holds a copy
       into the project, not done, "Copy" and a line per copy in the order
       asked: "Copying acme/widget from github.com…" for the one running,
       "Waiting to copy" for one after it, "Adopting acme/widget into
       Widget…" for one made, "acme/widget is in Widget", ticked, for one of
       the rows' in, and for one failed the forge's words and "Copy again",
       which asks it once more; an empty one the sheet below asked says "Add
       a repository" and "Making ORG/NAME…" in the same way, and a repository
       the sheet asked leaves the lines once in and reads as any in the
       project, since the rows' intent alone names copies; with the rows'
       copies not all asked, after a restart between Ready's project and its
       copies, not done, on the Home that is open, since the rows don't say
       which project Ready made, "Copy ADDRESSES" with "Copy", filled, one act
       for them all, under Ready's keys so that the engine answers a copy
       already asked with its first answer, an address being asked once a
       making row or the forge's repositories holds its org and name; while
       Ready's adoption is
       out, not done, with no act, "Adopting ORG/NAME into PROJECT…",
       "temper can change its code once it is in."; with a first
       repository to adopt, not done, "Adopt a repository", "ORG/NAME,
       made on your Forgejo at set up, is in no project yet.", the
       refusal's words after it (`../forge/family.md`, 6) when Ready's adoption was refused,
       with "Adopt", filled, which sends that adoption again; with none,
       on GitHub, not done, "Adopt a repository", "temper’s App reaches
       its repositories on ACCOUNT.", ACCOUNT the first accepted
       installation's, with "Adopt", filled, to `Adopt { project }`,
       whose picker is the mock's; with none, on an owned or managed
       Forgejo connected, not done, "Add a repository", "Your Forgejo has
       none yet. Until one is in, temper talks and plans but changes no code.",
       with "Make an empty one" and "Copy a public one", small, and the
       quiet "Adopt another…", to `Adopt { project }`; otherwise, not done, "Adopt a
       repository", "Until one is in, temper talks and plans but changes no
       code.", with "Adopt", the same. Its lines say "temper", lowercase at a
       sentence's start as everywhere, since Chats is not in the rail while
       the card shows (below). The adoption being out is the
       kept request's fact: after a reload jig replays that key and payload,
       not a Home press. Pending is not a refusal and has no retry. A
       confirmed first adoption shows the named repository in this project
       even before the forge watch catches up; it never exposes “none yet”
       or “Adopt” in that interval. Once the rows catch up they supply
       the fact. Neither source says that CI passed. An unknown says “It
       is not known whether ORG/NAME was adopted.” Before offering a new
       attempt reconcile with a fresh project repository listing and any
       kept ask. If the project has a repository, never submit another
       first adoption or change its settings. Otherwise offer the existing
       Forgejo act for a still-eligible first repository, or the adoption
       form. Show a refusal's words also when the form is the recovery.
       If the automatic GitHub branch prefixes are occupied, say so and
       direct the person to choose an unused prefix in the adoption form.
       A new act gets a new jig key. A restart with no kept ask and no
       repository offers the ordinary Home recovery; it never completes
       the missing write by guessing which project Ready made.
       *The sheet of "Make an empty one" and "Copy a public one"* is the
       page's state, not an address: a modal sheet with the look of
       Forgejo's on the welcome (`welcome.md`, 1, *Forge*), "Add a repository to
       PROJECT", the muted "Made or copied on your Forgejo, then in this
       project at once.", the legend "A repository", "An empty repository"
       with "A README and a starter CI check." and its two fields, and
       "Copies of public repositories" with "Copied into your Forgejo from
       GitHub or another git host, to play around with. Nothing is sent
       back." and its addresses, opened at the one pressed. Both lines are
       the sheet's own words: the welcome's sheet offers the sample in the
       empty repository's place, and says "your local forge" where this
       sheet, which opens on a managed Forgejo too, says "your Forgejo"
       (the look request `local-forge`). Then "Cancel", also Escape; and the
       primary "Add it". Its fields are read and its alerts said as the
       welcome's are. It sends `MakeRepository` `into { project, home: true
       }`, the first of several the home, under keys of its own; the step's
       lines above say the rest, with no toast. It is for this state alone:
       `../../draft/repository-copies.md`, 9's "Add repositories" stays
       Settings' (the user, 2026-11-11), and the step's "Adopt another…" and
       "Adopt" reach it there, as the gallery's `sheet-from-home` draws
       (`../forge/family.md`, 3).
    2. "Start a chat", "One conversation for any size of work: land what
       you make together, or hand agents a change, a goal or a
       milestone.", with "New chat", filled. Done once a chat of this
       person in this project, live or ended, isn't Ask temper's. Use
       Chats' scope and Ask temper's distinction, and look through its
       closed pages until a match or their end, independently of what
       page the person is reading. Before a match or exhaustion the
       answer isn't known; a later chat can make a no into a yes.
    3. "Choose how work runs", "N ways come with temper and run as they
       are. See them, add more from the gallery, or write your own, now
       or later.", N the offered count, with "See the ways", outlined,
       to How work runs.
  - *The new chat sheet,* from step 2 and "+ New chat" in the rail, is
    page state, not an address. "Chat in your terminal", then "You work
    with agents in the terminal. This page shows where things stand and
    what needs you." On an owned box, "In the terminal running temper
    box, go to PROJECT with /project, then type at its prompt:" over a
    drawing of the launchpad's prompt, then "Or open another terminal
    and run:". The command with Copy is `temper` at the box's default
    origin `http://127.0.0.1:8367`, else `temper ORIGIN` with the page's
    origin. A remote deployment omits the box instructions. At the
    foot, "Chat in the browser instead", a quiet link to New, and
    "Done". Escape also closes the sheet. No chat starts by opening
    the sheet or copying the command.
  - *Its ways step,* done by any of these facts:
    while the project's `ways` document names a live change written
    from a batch of ways, `writing`, or says the home holds its own
    `ways.toml`, `own_ways` (`../forge/records.md`, 13;
    `../../domain/forge/change/written.md`, 7), or while the person's
    dismissals name `Ways { project }`, Keep these with no edits pressed on
    that project's ways on any device (`../forge/records.md`, 8). Otherwise
    left once a ways panel says neither `writing` nor `own_ways` and the
    dismissals say nothing done (a refusal or end of the dismissals read
    also says nothing done). An unopened, unanswered, refused or ended
    ways watch says unknown, not left. A written change that ended without
    landing leaves it to do, since nothing was written. A reader-side fact, as the skip is:
    no flag says the step is done, and each of its sources is the engine's,
    so a refresh, a restart or another device computes the same;
    `home::ways_step` computes it from the document and the dismissals'
    answer for that fact.
  - *The rail and the tab bar,* while the card shows: on Home and Ask
    temper's opening, "Home", "Ask temper", "How work runs" and
    "+ New chat", with "Deployment" at the foot. The phone keeps its
    three equal tabs, "Home", "Ask" and "Deployment"
    (`../view-navigation.md`, 1). When the card goes, both are whole
    again; every other page keeps every row.
  - *"Skip"* sends the FORGE request `Dismiss { to_begin(project) }`
    (`../forge/records.md`), one act, one request (`../root.md`, 1.6), and the card goes at once, while
    it is out and for as long as the person's dismissals name the
    project, so another device's Home drops it when the skip commits.
    Refused, or lost, the card comes back with "temper couldn't keep
    that. Try Skip again." under its line; *unknown,* the subject
    answers it, and nothing is said. A skip is never undone, and nothing
    is lost by it: the repository's act stays on How work runs'
    Repositories tab, and the rail keeps New chat and How work runs.
  - *Until it is known:* To begin waits for the repository, chat and
    ways facts and the person's To begin dismissal, so that a project
    skipped or done never flashes it. A repository or chats read refused
    or ended counts as delivered with its step left; a dismissals watch
    refused or ended leaves To begin out, since nothing then says it
    was not skipped. While any step is unknown, Home draws as without To
    begin: its ordinary Brief or Dashboard, in its loading state before
    the page's facts arrive. The ways step's independent fact can still be
    read on How work runs.
  - *The line client* prints the three steps, their lines and their
    done states; the interactive terminal keeps its own launchpad.

## 2. Later

None.
