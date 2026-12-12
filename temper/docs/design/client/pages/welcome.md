# The welcome

## 1. The page

### 1.1 Welcome and Forge

- **The welcome** (`welcome.html`) is one page, `Welcome { step }`, its
  step Welcome, Forge, Model or Ready, at `/welcome` and
  `/welcome?at=welcome`, `forge`, `model` or `ready` (`../web/addresses.md`, 1); its
  words are its mockup's (2). The tab's title is "Welcome · first run ·
  temper" on every step (`../web/look.md`).
  - *Whether it shows* is the document's
    (`../../protocol/configuration/engine.md`), which the domain learns
    from the deployment's read (`../forge/records.md`): the forge's side reads it when a
    link first becomes live and each time one becomes live after it was
    not, as it reads the playground (`../forge/family.md`, 7), and keeps the last answer. A
    read refused, failed, ended or not served, with no answer kept,
    reads as no welcome. Until it has answered, the page draws temper's
    name alone: no line of the box's, no step and no heading. With no
    welcome, the page at any step, `/welcome` and each `/welcome?at=`
    alike, moves on to the inbox, its address replacing the welcome's,
    and the store's state is not judged: the rest of this entry holds
    where the document shows it.
  - *Its frame* is the top bar (`../view.md`, 1; the look requests `outside-pages`
    and `welcome-top`): temper's mark, a link to `/` (named "temper"), and
    the steps, then the top bar's right: the link region alone, which the
    browser draws only while it says "Offline". No person's name and no
    "Sign out", at every step: where a person signs out during the welcome
    is not decided (`welcome-top`, 2026-11-12). No project, navigation or switcher, and no accounts' banner
    (`../view.md`, 1); the playground's line while the playground is leaving, as on
    every page but `Chats` and `NewChat` (`../forge/family.md`, 7, `../view.md`, 1, `welcome.md`, 2). Each
    step's heading is the page's level-1 heading.
  - *temper box's line* is the Welcome step's alone, in its main under the
    cards' note (*The Welcome step*, below), not in the bar; Forge, Model and
    Ready draw none. It says what this
    temper is for, in fixed words: "**temper box** · on this machine,
    to try it · more later, from Settings · Run temper on a server ↗",
    the last an external link to temper's help on running a server
    (`temper/crates/temper-docs/help/server.md`), the welcome being a quick way to
    try temper, not a deployment's wizard (the user, 2026-11-04).
  - *Its steps,* after the mark, before the top bar's right, are
    a list named Steps of four links,
    each to its own step in every state: Welcome to `/welcome?at=welcome`,
    Forge, Model and Ready to their `?at=`, with no choice or way. They
    are the welcome's own, not the flows' list (`../view.md`, 2, A flow's parts), which
    `ConnectForge` and `ConnectModel` keep. Each draws its number or its
    tick in a ring, then its label; below 760 px only the current step's
    label shows. The step at the address is current, always, a choice or a
    way in it among them: Ready stays current, its "4" black, when its
    forge and model are done. A step is ticked when it is done and not
    current: Welcome is done at any other step or once a real forge is
    kept; Forge once a real forge is kept, even under way; Model once a
    model is usable; Ready never. The terminal prints the list as text,
    its links as the acts it offers any link (`../line.md`).
  - *`/welcome?at=welcome`* opens the Welcome step, its link's address,
    whatever the store's state, once its facts are in; only a whole state
    moves on, to the chats page, as `/welcome` does.
  - *The store's state* is judged at `/welcome`, once each time
    the page opens, when its facts are in, from the forges the store
    keeps, the accounts and `me`'s projects (`../../protocol/setup/owned-repositories.md`, 1 and `../../protocol/setup/playground.md`
    ; `../../draft/first-run-projects.md`, 4). A
    real forge is one of the `forges` watch's rows other than the
    playground's (`../forge/family.md`, 7); it is connected when its row says connected
    and, on GitHub, an installation is accepted (`../forge/deployment.md`), an
    owned or managed Forgejo's first repository being made before it
    connects (`../../protocol/setup/owned-repositories.md`, 1); a model is usable as below;
    and the person has a project when `me` lists one in which they hold
    a role. No adoption is read.
    - *Empty:* no real forge kept and no model usable. The step shows
      its cards (*The Welcome step,* below).
    - *Unfinished:* neither: a real forge kept, but none connected, or
      no model usable, or a model usable with no real forge, or no
      project. The page opens at the step left undone, Forge while no
      real forge is connected, else Model while no model is usable,
      else Ready, its address replacing the welcome's.
    - *Whole:* a real forge connected, a model usable and a project.
      The page moves on to the chats page,
      its address replacing the welcome's, so that back does not return
      to it.

    For a person whose role does not hold the deployment's forges
    (above), the forges are not theirs to set up, and the model alone
    decides: whole once one is usable, empty otherwise. A model is
    usable, with no playground read, when the `accounts` document says
    so, its `usable`, which counts the configured model too (jig's
    `client/domain/contract/documents.md`, 1); and while a playground is read,
    when an account of that document is usable whose LLM provider is
    not the playground's, or, for an owner, one of the deployment's
    (`../forge/family.md`, 7). While the playground runs, its forge and its model count for
    nothing, so the store reads as it would without it: empty, unless
    an account of the person's own, added before, is usable, which
    makes it unfinished at Forge (`../forge/family.md`, 7). Its facts are
    in once the deployment's read and the playground's have answered,
    a playground or none,
    the `accounts` document is delivered, its accounts as far as it
    shows them, and the `forges` watch has delivered its rows. A read
    refused, failed, ended or not served is in, with nothing in it: no
    playground, no account, no forge, so that the page never waits on
    a read that will not answer. Until its facts are in, the step shows
    its heading alone. Its other steps never move on of their own.
  - *The playground is offered* where the document shows the welcome,
    while no real forge is kept: the
    Welcome step's card, "Try the playground", and the foot's "Try the
    playground instead" on Forge and Model. Once one is kept it is
    offered nowhere, and a start is refused as not offered
    (`../../protocol/setup/playground.md`): an unfinished forge is started over
    first (below), and a whole one never. A real account alone does not
    end it (`../forge/family.md`, 7).
  - *The Welcome step* draws "Set up temper"'s card, then, while the
    playground is offered, "Try the playground"'s and the note under them;
    not offered, both are left out. Then temper box's line (*temper box's
    line*, above), a paragraph of its own under the note, or under the
    cards where there is no note, in the welcome's look
    (`../web/look.md`, *The welcome's look*). With a real forge kept, the card's
    button reads "Go on setting up" and goes to Ready when a model is
    usable, else to Model; with none, it reads "Set up temper" and goes to
    Forge.
  - *"Try the playground"* sends `StartPlayground` while no playground
    is read (`../forge/family.md`, 7), and the welcome stays: its card
    shows the start under way, then its failure, if it fails (2, *The
    playground's start*), until the playground's project's Home opens
    with the guide (2), once the playground runs and `me` lists the
    project, which the start's acts make
    (`../../protocol/setup/playground.md`). No other page shows between
    them, so no page says "No project yet" on the way (the look request
    `playground-arrival`). A start chosen off the Welcome step, by the
    foot's "Try the playground instead" on Forge and Model, by the page
    with no project's "Try the playground" (`README.md`), opens the
    Welcome step at `/welcome?at=welcome` first, as a new entry, so that
    its card shows the start. Home then opens in that Welcome step's
    place, and as a new entry over a Welcome step the person pressed on,
    so that back leads where it led before the start. While the start is
    out and until Home opens or the start fails, the card keeps its
    place and words, whatever the playground's read answers meanwhile.
    *"Set up temper"* opens its Forge step. Its card comes first, the
    default, its button the step's one primary act, the playground's
    card after it, its button secondary (the user, 2026-11-04). It
    names the forge and the model in short, in fixed words: "Your
    forge: a Forgejo temper runs for you, or GitHub. Your model:
    ChatGPT or Claude.", the forges and the plans v0.1.0 supports (the
    user, 2026-10-26), not the offered `me.providers` ways.
  - *Forge* is `ConnectForge`'s Choose and Details (`../forge/deployment.md`),
    its Choose two cards, Forgejo's first, the default, headed "Local"
    (the user, 2026-11-19, the look request `local-forge`), "A forge of
    your own: temper starts Forgejo on this machine and manages it. You
    can import existing repositories into it, from GitHub or
    elsewhere.", whose one way,
    "Run on this machine", opens Forgejo's sheet (below), then GitHub's
    (`../forge/deployment.md`); a Forgejo deployment of the
    person's own is connected from the forges page, not here (the user,
    2026-11-04). Its choice is in the welcome's address (`../web/addresses.md`,
    1);
    inside a choice, the foot's one "‹
    Back" returns to Forge's Choose. The welcome has no "‹ All
    forges"; `ConnectForge` keeps it. Its foot, on Forge and Model, is
    "‹ Back" and, while the playground is offered, "Try the playground
    instead": a set up half done is left by no act of the foot's
    (the user, 2026-11-04). The step connects a forge and
    nothing more, on every kind: it adopts no repository and asks no
    project's name (`../../draft/first-run-projects.md`, 4).
    *Forgejo's sheet* (the user, 2026-11-04; its words and the sample,
    2026-11-19, the look request `local-forge`) is Forgejo on this
    machine's Details on the welcome, and on Settings' Connect a forge,
    which opens the same sheet: a modal sheet over Choose, at its
    address (`../web/addresses.md`, 1), headed "Local forge", with
    "temper starts Forgejo here and connects to it; you connect your
    model meanwhile."; then what it starts with, "Start it with", three
    choices, each a card with its line, the chosen one's own fields
    under it:
    - "A sample project", "A short shell script with tests and CI. Use
      it to explore temper’s features.", the default, with no fields and
      no name shown: the repository is `work/hello`
      (`../../protocol/setup/owned-repositories.md`, 1, *The sample*);
    - "Copies of public repositories", "Copied into your local forge
      from GitHub or another git host, to play around with. Nothing is
      sent back.", its addresses "one per line", `github.com/owner/name`;
    - "Nothing for now", "Your first project opens with no repository.
      Make or copy one later from temper’s UI, or adopt one you push
      yourself.".

    The empty repository is not among them: Home's "Add a repository"
    keeps it (`home-to-begin.md`, 1), and ctl's `forge setup` asks it
    (`../../protocol/setup/owned-repositories.md`, 1).
    Its foot is "Cancel", also Escape, back to Choose, then the primary
    "Run on this machine". Run sends the `SetUp` that makes the forge
    (`../forge/deployment.md`), its first repository as the choice says
    (`../../protocol/setup/owned-repositories.md`, 1):
    - the sample, `empty` with `work`, `hello` and `sample`
      (`../forge/records.md`), the repository made unadopted, with
      nothing to write and so no alert of its own;
    - copies, each non-empty line read as an address: `http://` or
      `https://`, `.git` and trailing `/` stripped; `HOST/OWNER/NAME`, or
      `OWNER/NAME` meaning `github.com`; then the source's own check
      (`../../draft/repository-copies.md`, 5.4). A line that does not read
      alerts `Not an address: LINE. Write it as github.com/owner/name.`;
      none at all alerts `At least one address, as
      github.com/owner/name.`; a seventeenth address refuses the batch:
      `At most 16 addresses.`
      Nothing is sent until all the addresses fit and read. The forge connects with no
      repository made, and the copies wait for Ready;
    - nothing for now, which makes none. Ready offers "my-project" and the
      plain lead.

    Refused, the refusal shows above the foot, in the set up's words
    (`../forge/records.md`); while a set up is pending, or the page is out of date, Run
    is disabled. Once the `SetUp` is accepted, the welcome moves on to
    Model, the set up running on.
    *A forge cut short:* a forge of the person's kept and not finished,
    not connected, or on GitHub connected with no accepted
    installation, is no choice. Forge's Choose shows it in their place
    (`../../protocol/setup/owned-repositories.md`, 1), in a card headed "not finished":
    "FORGE · not finished", FORGE its name (`../forge/deployment.md`); what its
    removal leaves, in the words of Remove on its row (`../forge/deployment.md`
    ); then "Start over", which sends `RemoveForge` with no
    confirmation of its own, the card having said what goes, and, once
    it is answered removed, opens the step's choices again,
    `/welcome?at=forge`, the set up's state dropped. An owned Forgejo
    set up afresh then takes its binaries from the cache
    (`../../protocol/setup/owned.md`, 6), its directory prepared anew. On
    GitHub, whose App's records are kept as they come, "Go on" comes
    before "Start over": it goes on to the App's installation, as
    Connecting's "Install on GitHub" does (`../forge/deployment.md`), and
    "Start over" removes the forge, the card saying that the App on
    GitHub stays the person's to delete. Under the card's words, the
    row's last connect's line, where it has one, says why its last way
    ended (`../forge/deployment.md`, the row's table). While the removal
    is out, both
    are disabled. An account added before stays: it is the person's,
    not the set up's, and the Model step shows it ready.
    *GitHub's way* from this step, "Connect GitHub", "Go on" or
    "Install on GitHub", goes in a new tab, and the step waits with
    the welcome's note in the choices' place, then moves on by itself
    on the `forges` watch (`../forge/deployment.md`, *GitHub's way, in a
    new tab*; the look request `github-new-tab`).
    A forge of the person's under way or connected is no choice either
    (*The Forge step with a forge,* below); but a GitHub
    forge with no accepted installation, or a Forgejo connecting
    as its admin, shows `ConnectForge`'s step for it in the step, at
    the welcome's Forge step's address with the forge,
    `/welcome?at=forge&forge=N`, where GitHub's way, its note and its
    end stay. While the
    step's address names a forge (`forge=N`) that is connected, as *The
    store's state* says, the welcome moves on to Model, its address
    replacing the step's, so that "‹ Back" from Model, to
    `/welcome?at=forge`, stays on Forge. Its first repository, made on
    an owned or managed Forgejo, waits unadopted: the person adopts it
    later, from the project's "Adopt a repository" (`../forge/family.md`, 4).
    *The Forge step with a forge:* for a personal forge under way or
    connected, GitHub with an accepted installation among them, the step
    is the heading "Connect a forge"; the lead "One forge is enough to
    begin; add others later, from Settings."; the forge's status, in the
    column, not the Model step's pane: under way a spinner, the forge's
    name, a muted line of `welcome_line`'s words and the disclosure "Each
    step"; connected a tick, the name and "connected as LOGIN · ORG/NAME
    made", on GitHub "temper’s App on ACCOUNT", ACCOUNT the first accepted
    installation's, with no count of repositories; then the primary
    "Continue", to Ready when a model is usable, else to Model; then the
    foot. A set up failed, a forge cut short, GitHub's installation and
    Forgejo's admin steps keep what this entry says of them.
### 1.3 Ready

    *Ready* is headed "Almost ready", with "Your first project can be
    created once your forge and model are ready.", until a real forge
    is connected and a model usable, then "Ready", with "Everything is
    connected. Create your first project, with ORG/NAME in it, and
    start working.", ORG/NAME the first repository its act will adopt
    or the first copy its act will ask, "with 2 repositories in it" for
    more than one copy (below), or, with none, "Everything is connected.
    Create your first project and start working."; then its one form
    (below), and after the form and before the foot, the pane, the region
    the Model step has, in its look and its place at each width, named "Forge
    and model", with two lines, Forge's then Model's, always, each the same
    parts: a mark, its name, strong, and each detail muted on a line of its
    own. Forge's is the Model step's region's line, as *The store's state*
    says: ticked, "FORGE · connected as LOGIN · ORG/NAME made" once connected,
    the last part while a first repository was
    made, and no such part for copies, which run at Ready's act, or
    "FORGE · CONNECTION" (with its "Each step" folded), or
    "Forge none yet · Connect a forge", one line, the link, to the Forge
    step, after " · ", as Model's is; Model's is *The try* above, and while
    a model is usable, as *The store's state* says (the one test Ready and
    the welcome share), with no try's fact, ticked, "ACCOUNT", the first usable account of
    the `accounts` document but the playground's (`../forge/family.md`, 7), by the kind of
    its usable source and who it is: "PLAN plan · WHO" for a
    signed-in plan ("ChatGPT plan · owner@example.com"), "PLAN
    subscription · through Claude Code, signed in" for a program's, and
    " · WHO" after it where its LLM provider gave an email
    (page 04 of `../../draft/archive/claude-sign-in.md`, 2), WHO
    the email its LLM provider gave (jig's `domain/accounts-lists.md`, 1)
    where it gave one, and otherwise the account's display, a program's
    having none;
    "BRAND API key · billed to the key’s organization" for a
    key, an account of no named provider by its whole heading (`accounts-words.md`, 1,
    An account); no model or effort, which are chosen apart from the
    welcome (`accounts-words.md`, 1; the user, 2026-11-04); or "MODEL" where no such
    account is usable (the configured model), MODEL a new chat's as
    the composer's line names it (`accounts-words.md`, 1); or, while
    a sign-in of the person's is under way on the `accounts` document
    and no model is usable, "Model PLAN plan · signing in…", PLAN
    its LLM provider's plan (`accounts-words.md`, 1), with no act, so that a person come
    back from the sign-in reads it as under way; or "Model none yet"
    with "Connect a model", to the Model step, and under it, where the
    person's last sign-in (the `accounts` document's `last_end`) ended
    with no account usable, that ending's words and acts as
    the welcome mockup draws them: declined, held or misconfigured,
    using `ConnectModel`'s words (`accounts-words.md`, 1, A sign-in), with a fresh
    "Continue with ChatGPT", and "Use an API key" for declined when
    offered. Any other refusal or failure says so in its words of `accounts-words.md`, 1,
    A sign-in, with the same fresh "Continue with ChatGPT": a sign-in
    that ends with no model usable never leaves Ready silent. These
    read `OwnerAccounts.last_end`, without retaining the signing page. The port-taken fact is not in that document
    (M-j); Not eligible remains Future in the mockup. There is no model
    line until the `accounts` document is delivered. After the lead,
    Ready's one form, its first project
    (`../../draft/first-run-projects.md`, 4): the field "Your first
    project", holding the offered name until the person writes another,
    at most jig's 64 bytes, kept while the page is left and come back
    to; then its one act, "Create your project", and "Rename it
    whenever you like.". While no real forge is connected or no model
    is usable, or while the form waits (*Its wait*, below), the act is
    disabled and the field's Enter makes nothing; once both are, and it
    does not wait, the act, or Enter, makes the project as
    named, without its outer blanks. The press fixes that name and exactly
    what the lead offered: the named first repository, the copy addresses
    in order, or no repository. No later read substitutes another.
    With no name written, it makes nothing and says "A name
    for it: NAME, or one of yours.", NAME the offered name:
    - *The offered name:* the first repository's (below) or the first
      copy's as it is, "hello" for `work/hello`, "widget" for
      `github.com/acme/widget`, so that a project's address is its
      repository's name (`../web/addresses.md`, 1): the characters that
      can't stand at its ends dropped, cut to jig's 32 bytes, then its
      ends dropped again, "github" for `.github`
      (`../../draft/project-addresses.md`, 4); "my-project" when the
      facts name neither (including GitHub without proof, or "Nothing for now"), or what is left is
      empty, out of jig's shape (jig's `domain/model.md`, 6.1) or a word
      temper reserves (`../web/addresses.md`, 1). It follows the
      forge facts, including the GitHub proof below, until the person writes in the field; what they
      wrote, even emptied, is theirs from then on. While the form waits
      on GitHub's discovery, the field offers no name (*Its wait*).
    - *Its request:* jig's `MakeProject`, named as written, on policy 1,
      the stock policy (`../../protocol/configuration/stock.md`), in the
      deployment's scope (jig's `domain/people/acts.md`, 1), one keyed
      request (`../root.md`, 1.6). Project and first-home attempts each use
      a freshly drawn jig engine key; only a kept request repeats, under
      its original key and with its original payload. From submit until the
      decision to open Home, neither a press nor Enter submits again. The
      field and act stay disabled; the act says “Creating NAME…” and then
      “Adopting ORG/NAME…”. These are the same controls, not another step.
    - *Made,* `ProjectMade { project }`: only when `me` lists that number
      may Ready adopt or open its Home. Membership by itself is not a
      project answer. A delayed membership never offers Create again.
    - *The name taken:* use only the person's `me` project whose name
      matches the submitted name ignoring ASCII case. With no match it is
      refused as below; never make a different name. Open a project that
      already has a repository unchanged. Only a project known empty takes
      the offered first repository or copies; missing facts are not emptiness.
    - *Its first repository:* an unadopted first repository made during
      setup on a connected Forgejo (`../forge/family.md`, 4); or, for the
      GitHub forge shown by Welcome, the proved repository of its sole
      installation (`../../protocol/setup/github.md`, 4), asked from
      whichever welcome step first observes that forge eligible.
      Ignore a result answered after the press;
      discard a proof on a changed installation or observing link. Never
      label a GitHub repository as made by setup. No proof means the
      existing adoption form after Welcome, not a new picker here.
    - *Its wait:* while that GitHub discovery is asked and not answered,
      the form waits, in the same controls, not another step, as
      “Creating NAME…” is: the field disabled, holding what the person
      wrote, else empty, never an offered name, so that no name is
      swapped for another; the act disabled, “Reading ACCOUNT on
      GitHub…”, ACCOUNT the sole installation's account login, as the
      Forge step's “temper’s App on ACCOUNT” names it (1.1); Enter, or a
      press, makes nothing and says nothing; the lead naming no
      repository. It waits so whether or not a model is usable yet. A
      proof ends the wait with the offered name in the field, unless the
      person wrote one, ORG/NAME in the lead, and the form enabled; no
      proof, a refusal or an absent row ends it with "my-project" and the
      lead naming none, as does a discovery its observation discards
      (`../../protocol/setup/github.md`, 4). The wait is bounded as
      *Its adoption* is: one longest client request retry span from the
      discovery's send, on the page's clock, never extended; a discovery
      asked again for a new observation has its own. Past it the form is
      enabled with the offered name, and a proof answered later still
      fills the field and the lead, unless the person has written in the
      field or pressed Create, when it is dropped, so that a press never
      takes a repository its lead did not name. Forgejo, copies and
      "Nothing for now" ask nothing and never wait.
    - *Its adoption:* once both project facts are in, ask once for the
      frozen target if still eligible, or open Home without a write. The
      keyed first-home act takes the normal owned/home path, with CI and
      no checks. It starts with `temper/`; on GitHub alone it can fall
      back to an App-specific branch prefix if `temper/` is occupied
      (`../../domain/forge/adoption.md`, 2). The setup-made branch is
      `main`; the proved GitHub repository takes its settings' default
      branch (`../../domain/forge/adoption.md`, 1 and 12). Stay on Ready until
      the durable answer, not the forge watch or a CI result. On success
      show that project's Home once; on refusal show the same Home with
      the reason. Bound the foreground adoption wait to one longest client
      request retry span from send, measured on the page's clock, never
      extended by progress. At its end open the same Home, pending if
      kept, unknown if the outcome is lost. No request is cancelled,
      dropped or sent again by that deadline. A later answer updates Home
      without navigating. Recovery is Home's (`home-to-begin.md`, 1).
      If the client closed after the project commit but before the
      adoption request was kept, no replay invents the missing request;
      the project and Home's existing offer suffice.
    - *Its copies:* with a row whose `starts_with` names copies, the act
      sends, in the project's scope, one `MakeRepository` (`../forge/records.md`;
      `forge/making.rs`) per address in the order given, its org and name
      the source's, `into { project, home }`, `home` true for the first,
      each under a key of its own, `welcome-copy-N`, N the address's place.
      All are sent at once, not waiting for the project's page: the
      engine's rows queue them. Home opens without waiting for copies; with
      “Nothing for now” it opens without a repository write. Home says how they run (`home-to-begin.md`, 1).
    - *Any other refusal, or no answer* (unknown past the retention):
      under the act, "Your project was not made: WHY",
      WHY jig's words for its refusal, or "It is not known whether your
      project was made.". After an unknown, reconcile the submitted name
      against current `me` and requests first: recover a project found
      through Home, don’t guess a follow-up write. Only a new attempt
      draws a new key.

    Under the form, while a forge is under way and not ready, "Forgejo is
    still setting up; this page moves on by itself."; then the pane; then the foot, "‹
    Back" to Model and, while the playground is offered, "Try the
    playground instead", as on Forge and Model. "Set up again" keeps its
    place, at its natural width.
    On a connected owned Forgejo whose page facts offer sign-in through
    temper (`../forge/deployment.md`), "Open Forgejo ↗" ends the Forge line, with
    the same `ROOT/user/oauth2/temper` address as Forges; no other
    forge's link is drawn. In the ticked line, the browser's ORG/NAME is
    the repository's link where it has an address (`../forge/deployment.md`, *A
    repository's link*): "ORG/NAME ↗", then " made".
- **With no project yet** (`../../draft/first-run-projects.md`, 2 and 4;
  the look request `outside-pages`): signed in, `me` read and naming no
  project, every address draws the column (`../view.md`, 1) in place of its page,
  but the sign-in page, the `Authorize` and approval places, the pages
  not about the work and `Welcome`: the level-1 heading "No project yet"
  and "Make your first one, or ask an owner to add you to theirs.",
  then the form "New project", its field named "Project name" above it
  and "Create", filled, beside it, the switcher's form and acts (`../view-navigation.md`, 1,
  *Projects in the rail*), its refusal under them. With the welcome
  (1), the column holds instead "Setting temper up makes
  your first project.", "Set up temper", filled, to the welcome, which
  opens at the step left undone (1), and, while the
  playground is offered and none is read (1; `../forge/family.md`, 7), "Try
  the playground", outlined. This replaces Chats' and `NewChat`'s
  bodies with no project and what any other address drew under the
  frame, the accounts' banner among them (the playground's line while
  it is leaving stays); the top bar offers no navigation (`../view.md`, 1), so the
  column's acts are the way on. Until the deployment's read answers,
  the address's page is drawn as for a person with a project.

## 2. The first run's words: the playground and the welcome

temper's phrasebook words the playground (`../forge/family.md`, 7; the mockups' first run)
by the person's name for it (with the user, 2026-10-23;
`../../draft/archive/first-run.md`, 2.3); OWNER/NAME is the playground's
repository, and the tours are copied from its read (`../forge/family.md`, 7.1):

- **The playground panel** (the look request `playground-timeline`) belongs to the browser frame of every page in its project. Its card is 264 px wide, fixed 12 px from the right, top and bottom; the page keeps a 288 px third grid column clear and centres in the remaining space even above 1366 px. Its guide button holds the 28 px ✦, “Playground”, and “Scripted model · in-memory forge”. At the head's upper right, an icon-only button has the accessible name “Fold the playground into the corner”. The timeline scrolls between head and foot on a short window. The foot keeps Start over quiet at the left and Exit playground outlined at the right. The rail's foot keeps its exit too. On a phone (760 px and narrower) there is no gutter: a button 8 px from the sides above the tab bar shows the tour icon, title, count, current step title and ›. It opens the full panel as a dismissible sheet. With no tours the head and controls remain available, with no timeline or invented step count.
- **Folded** (`playground-tour-fold`): on a wide page the panel and its 288 px gutter give way to a 248 px corner button. The chat's top bar and pagebar leave 272 px at the right. The button names the tour, count and step; it shows the elapsed time and a small node with the live, waiting or person's-step look, or Done and the last title with no node. Without a tour it shows the playground mark and backends. Its reverse icon unfolds it; the browser keeps the choice across pages and reloads. Starting over or leaving unfolds the panel to show status and retry. The phone's sheet has no fold control.
- **The arrival guide** opens once in this browser on arrival, or when the panel's guide button is pressed, never on a new step. “This is the playground” says “A scripted model and an in-memory forge are used as backends. Nothing here is real work.” The native modal takes opening focus (`../web/look.md`, 15); ×, Escape and backdrop dismiss it without changing tour or page. Behind it fresh Home already shows the first tour at Ask for it. Choosing a tour selects it on the panel and closes the guide, without sending or navigating. Only the guide lists the tours.
  The standalone site playground omits the Exit playground button from the guide and the panel (`../../playground.md`, 7).
- **The arrival guide in colour** (the look request `playground-arrival`), after Ask temper's cards and Home's tile labels:
  - *its head:* temper's ✦ mark in the signal's colours, 40 px, beside
    the heading, the description under the heading;
  - *its tours:* "Take a tour", in a tile label's look, over the tours
    as cards, two to a line, one on a phone, each one button named
    "Start TITLE" holding the tour's icon, its title and its length, a ›
    at its right. The icon and its tint are the tour's by its name:
    `pair` two speech bubbles on Ask temper's blue, `milestone` a flag on
    its teal, any other name the bubbles on the blue; at night, Ask
    temper's night tints. A started tour keeps its card, icon, title and
    length, not pressable and without the ›. With no tours (Widget's
    story), neither the label nor the cards show. A refused tour's
    status shows under the cards;
  - *the terminal line* on a paper strip, the steps' terminal icon at
    its left, `temper` in a mono chip;
  - *its foot,* over a hairline: "Start over" quiet at the left, "Set up
    temper" outlined at the right;
  - *the dialog:* 16 px corners, no border, a shadow and a hairline edge.

  Tab from the opened guide reaches the ×, each tour's card, "Start
  over", then "Exit playground". The terminal's launchpad and its arrival
  are unchanged.
- **The tour timeline** takes its order, words and visible destinations from the tour read (`../forge/family.md`, 7.1). Its head shows the tour card's icon, title and “N of M”, N the step at hand, or “Done”. Pair uses Ask temper's blue; milestone its teal, with their night tints. Steps form one line of dots. A passed step has a pale tick, tinted line below it, its title in secondary ink linked to where it happened; the change or milestone goes to its Work page (`/work/N`), not Tasks. Ahead shows only a faint title and small hollow dot. Never ring the page's cards or move focus when work advances.
  - *The person's move:* a ringed dot calls softly every 2.4 s (not under reduced motion); title, words, the request or question quoted on the tint's wash, and the step's button. “Send it in a new chat” arms the selected unused tour and, only on that key's success, sends exactly its request once by the ordinary new-copy chat act. The new chat opens with the model answering, not a prefilled composer. “Accept the offer” accepts only the bound standing offer and shows its chat. “Answer on Needs you” opens that exact question; only the person chooses the answer. A refused start or act puts its refusal below the button. Stale or repeated presses cannot start another chat or accept a different offer.
  - *While waiting for the offer:* Ask for it is done, the count is 2 and Accept the offer has a spinner, the agent's waiting words and where to look. Once the offer stands it becomes the person's move. A live step has a beating dot, title, elapsed time in mono, words and where to look. Other visible destinations are full-width navigation links in the step's button look, 6 px apart below its words. The current page and terminal tab are quiet lines under them. On the question's own page the step says “This page: choose an answer” instead of offering navigation. Pair's Watch it go points to the chat's change card, Home's Work and Progress and the Status tab. Milestone's Work starts, Side by side, A check fails, Repaired and Answered point to its Work page, Home and Status; its question points to Needs you and the terminal's Needs you tab.
  - *After the person answers:* “A question” becomes a passed step with a link to that answered question on Needs you when visible. “Answered” is live, “8 of 9”, with elapsed time counted from the accepted answer and no answer prompt. If the milestone completes before the answer is observed, the timeline goes to Landed without showing Answered as live.
  - *Finished:* a filled tick, what landed and its link. Below a hairline “Next” offers only the other, unused tour on its card, which selects it just as the guide does. The milestone card reads “About three minutes” here and in the guide. With both taken the last tour remains finished and there is no Next. Tour completion does not end the playground or show an account banner: its scripted model still serves the project until reset.
- **Start over** in the browser (`../forge/family.md`, 7) closes the guide and holds the current page inert and dimmed. The panel head and body fade; above the foot's buttons: “A fresh playground opens here in a moment.” Start over reads “Starting over…” with the welcome spinner, disabled and busy, Exit playground disabled. Hold this frame while ending the old playground and starting its replacement, even between memberships. Neither Welcome nor “No project yet” shows. Home opens directly with a fresh guide and timeline, by reload if necessary. A failed start shows “The playground did not start: WHY.” as below, in the foot, with “Try again” instead of Start over. Exit playground is the separate exit to Forge; while leaving the foot says “Leaving the playground…” and no panel control takes a press.
- **The playground's start,** on the Welcome step's "Try the
  playground" card (1, *"Try the playground"*; the look request
  `playground-arrival`): while this client's start is out, its read
  answering starting, or running before Home opens
  (`../forge/family.md`, 7), the card's button reads "Starting the
  playground…", disabled and busy, and the set up card's act waits,
  disabled, taking no press; the cards keep their headings and words.
  Once the start failed, the card shows under its words, in the busy
  button's place, "The playground did not start: WHY." with "Try
  again", WHY "its fakes did not start (BOX'S WHY)", "the scripted
  model's account was refused", "OWNER/NAME was not adopted" or
  "Playground forge did not connect", and the set up card's act is
  pressable again; "Try again" starts it again, the button busy as
  before. A failure with no playground read draws no sentence: the card
  offers "Try the playground" again. Its look is
  `../web/look-welcome.md`, 1.
- **`NewChat` in the playground's project** shows its context and `.meta-line`, not a second tour launcher. A story with tours shows no suggested tour requests. Only a story without tours, like Widget, keeps its `.starters` list named “Suggested requests”, one button per cue in read order. The model's name
  is the picker's closed line's alone. A chat starts with its first
  message, so the start has no task and no number. Once a suggestion or
  the composer starts the chat, its copy opens in place of `NewChat` and
  keeps the frame (`chat/README.md`, 2; `README.md`).
- **The context line,** at the thread's head (`chat/conversation.md`, 2), in `.meta-line`'s look: on a chat's page,
  "PROJECT · OWNER/NAME on Playground forge", PROJECT the project as
  the switcher names it; then "Signed in
  as the deployment’s owner" while `me`'s role on the deployment is
  `Owner`, else "Signed in as the project’s owner" while the person's
  role on the project is `Owner`, else "Signed in as NAME", the
  person's name as the rail shows it. On `NewChat`,
  OWNER/NAME alone, since the switcher names the project (`../view.md`, 1). OWNER/NAME is a node of its
  own, for the look.
- **The composer's line,** for the playground's LLM provider: "Using
  Scripted model · Default" (`accounts-words.md`, 1). The scripted model's provider serves
  one model, so the line names no other. In the playground's project,
  the one that allows it, a new chat's line is the scripted model's; a
  chat the scripted model ran keeps its line after it, since it keeps
  its account (jig's `domain/accounts-uses.md`, 1.3; `../../protocol/setup/init.md`, 6).
- **Its names:** the phrasebook names the playground's provider and
  model "Scripted model" and its forge "Playground forge", from the
  read's numbers, whatever names the records hold
  (`../../protocol/setup/playground.md`). Its project is an ordinary project,
  named by the name its record holds wherever a project's name shows,
  in the switcher, the context line, the chats, a task's page and the
  inbox: the story's project name on arrival, its new name once renamed.
  No fixed word names it.
- **The welcome** (`welcome.html`; `../../draft/archive/first-run.md`, 2.3): its
  steps' words, their order and their acts are its mockup's
  (`mockups/welcome.html`, at the states its worlds list), the set up
  card's model sentence among them (`accounts-words.md`, 1). Beyond them: a move is a link
  (`../web/addresses.md`, 1); the foot's "‹ Back" goes to its step's Choose
  inside a choice, otherwise to the step before, and its "Try the
  playground instead" shows while the playground is offered (1).
  A forge cut short reads "FORGE · not finished", with "Go
  on" on GitHub and "Start over" (1). *Where it departs
  from its mockup, for now* (`../../draft/first-run-projects.md`, 4; the
  mockup is not edited): the Forge step's Details have no "Into a new
  project, named" and the step no "Choose a repository to start in";
  the forge's line names no project, "FORGE · ORG/NAME · CONNECTION"
  and "✓ FORGE · connected as LOGIN · ORG/NAME made, in no project
  yet"; Ready's pane has no "Project PROJECT,
  with ORG/NAME" line, and its act finishes the first adoption as in
  section 1.3, in place of "ORG/NAME is ready", "It opens once
  ORG/NAME is made." and "Adopt a repository"; and the chats page of a
  project with no repository says "No repository yet", with "Adopt a
  repository" (`README.md`).
  *Where it departs from its mockup, since 2026-11-04* (the user's
  greenfield pass; the mockup is not edited): the frame holds the
  steps, then the link region alone, no person and no "Sign out", and
  temper box's line stands under the Welcome step's cards (1, *Its
  frame*; the look requests `outside-pages` and `welcome-top`); the
  Welcome step's "Exit playground" card comes first and is the default,
  its words "Your forge: a Forgejo temper runs for you, or GitHub. Your
  model: ChatGPT or Claude.", the playground's card after it, "A
  scripted model and a forge, built in. A taste of how temper feels,
  with nothing to connect.", and under them "Tried the playground
  first? Set up whenever you like; the playground then steps aside.";
  Forge's cards are Forgejo's, headed "Local", "A forge of your own:
  temper starts Forgejo on this machine and manages it. You can import
  existing repositories into it, from GitHub or elsewhere.", with "Run on this machine"
  alone, which opens Forgejo's sheet, then GitHub's; Model's lead is "temper’s agents run on a plan you
  sign in to.", its cards the plans alone, each with its muted line;
  the forge's ticked line reads "✓ FORGE · connected as LOGIN ·
  ORG/NAME made"; the foot has no "Later"; and
  Ready is the user's greenfield mock's: "Ready" once its forge and
  model are, "Almost ready" until then, each with its lead, then the
  first project's form, the pane's lines a strong name then what they
  say, the model's naming the account and no model (the request
  `model-check-pane`), its form's
  name the first repository's, or "my-project", until the
  person writes another, "Create your project" and "Rename it whenever
  you like.", the lead naming the repository the project starts with,
  as the mock's Ready does (1).
  *Its look* is the welcome's own, scoped to its frame (`../web/look.md`
  , The welcome's look).
- **Not drawn:** the mockup's placeholder, "Try a suggested request…"
  (`../README.md`, section 5).

## 3. Open questions

- **Ready's note on a forge not Forgejo's** (1, *Ready*): "Forgejo is still
  setting up; this page moves on by itself." shows while any forge is under
  way and not ready, so a GitHub forge connecting or waiting for its
  installation reads as Forgejo. That request has those words alone.
  Default: as it stands.
- **The first run walked whole, kept** (1; `../web/journeys.md`, 9):
  that request has Forgejo then Claude or ChatGPT then Create, and "Nothing for
  now" then "Make an empty one", walked in a browser by a throwaway driver.
  `welcome-set-up` stops at Model, once its forge is set up, and
  `project-landing` starts on Home; the process tier and the client's world
  hold what lies between, apart. Default: so.
- **A whole welcome's page** (`../root.md`, 1.4): a browser at `/welcome` once the
  welcome is whole moves on to the chats page, where Ready's act and "+
  New project" open a project's Home (`README.md`, `../view-navigation.md`, 1). Default: the chats
  page, since the look request `project-home` named Ready's act alone.
- **A taken name at Ready** (1;
  `../../draft/first-run-projects.md`, 9): a person who made a project of
  the name Ready's field holds, the offered one unless they wrote
  another, before finishing the welcome, from the column's or the rail's
  new project (`../view-navigation.md`, 1) or ctl. The user's to decide: open it, or make "Hello 2".
  Default: Ready opens the person's project of that name and makes no
  other
  name, the reading the draft's status records while the user is
  away.
