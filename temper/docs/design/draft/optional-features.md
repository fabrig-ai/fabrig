# Optional features

Draft, 2026-12-07, from a session with the user that day. Two features
become optional, both off by default: the status agent, a project's
setting switched on in the TUI's Config tab; and two of the person's
own pages, "What temper remembers about you" and "Telling you", behind
a switch in the client's code that no build turns on. The user: "I'd
like to make the status agent optional and off by default, and in case
it's off the Home page in the web UI should always render the
dashboard"; "the switch to turn it on should be in the Config tab of
the TUI (and none in the web UI)"; "status will be per-project"; and,
of the two pages, "a code switch …, off by default in every build, and
the relevant web UI elements will be hidden via code behind that state
variable (possibly with a backdoor for just tests …)".

## 1. In one page

- **What it is for.** A project gets a brief from the status agent only
  if its owners ask for one, so a project that never asks spends nothing
  on briefs. Two pages that dev.fabrig.ai doesn't use leave the product
  until they are released.
- **The status agent's switch** (2) is a temper setting of each
  project, kind 23, off where it has no value. The project's owners
  change it, and the TUI's Config tab is the one place that draws a
  control for it (5). The web draws none.
- **The engine** (3) prepares, defers and starts no brief while the
  project's switch is off. The status document says whether it is on,
  so every page that draws a brief learns it from a document it already
  watches.
- **Home** (4), while off, opens on Dashboard and stays there: no
  Brief/Dashboard switch, no brief, no Refresh. The TUI's Status tab
  draws no brief while off.
- **The Config row** (5) reads the setting itself and changes it with
  jig's `ChangeSettings`, as How work runs' controls do.
- **The playground** (6) keeps the switch's default: it lays no value,
  so its project is off and its Home shows the Dashboard alone.
- **The two pages** (7) are hidden by a switch the client's root holds,
  off in every build. Tests and the gallery turn it on with one method,
  and a boundary test checks who calls it. The engine's side of both
  stays as it is.
- **No upgrade code** (8). The store takes the new kind through a plan
  derived from its schema texts. Every project on dev.fabrig.ai starts
  with its switch off, and the user turns it on where they want it.
- **Out of scope: standing roles.** Their configuration is to move into
  a project's `.temper/`, in a later draft. Until then the rail and the
  TUI's Team tab stay as they are, and nothing here changes them.

## 2. The status agent's switch

A temper settings kind (`../protocol/configuration/settings-kinds.md`,
1), next to a project's areas and triager, kinds 14 and 15:

- **Its scope and number:** each project's, number 1. The project's
  owners decide it (jig's `domain/people/acts.md`, 1: a `ChangeSettings`
  needs the owner of each project whose items it names).
- **Its value:** a `StatusAgent` record in temper's codec, `on`, a bool.
  Its bound is the kind's encoding.
- **Its default:** off. A project with no value is off, and so is one
  whose value was removed or reset. The stock gives it no value.
- **Judged by the forge,** as the welcome is (kind 20): a value that
  doesn't decode is refused. A removal or a reset is always accepted.
- **Kept and erased** by the forge in its family `Setting`, like the
  other project kinds, and erased with its project, as kinds 14 and 15
  are (`temper-engine-domain-forge`'s `kinds.rs`).
- **Named** `project-status-agent`, with the `project`, in a settings
  file and in a run's `settings`, `see` and `propose_settings`. Its value
  is `{"on": true}`. Any party with a role in the project can read it.
  So `temper ctl settings` can set it, and Ask temper can propose it as
  it proposes any setting (the user, 2026-12-07). A proposal card in the
  web is the generic card for any setting, not a control of its own. It
  names the setting in words, "The status agent on PROJECT: on", not by
  its number.
- **Its schema:** the store's `SettingValue` gains
  `status_agent: StatusAgent`, its last arm, and both the store's and
  the client wire's schemas gain `record StatusAgent { on: bool }`, as
  `Welcome` is in each, with their maps (`temper-protocol-store`'s
  `store.maps`, `temper-engine-service-vocabulary`'s `client_wire.maps`)
  and generated code made again. The vocabulary's `settings::Kind`
  gains `ProjectStatusAgent`, number 23. Kinds 16 to 19 stay reserved,
  and 21 and 22 are taken.
- **Carried wherever a kind is listed,** as kind 15 is: the stock's
  declaration and bounds (`temper-engine-service-stock`'s `kinds.rs`),
  the root's project-scope reads of a value and of a revision
  (`temper-engine-domain`'s `route/kinds.rs`), the settings file's parse
  and render (`temper-settings-form`), `temper ctl`'s settings
  (`temper-client-tools`' `settings.rs`), the host tools' named forms
  (`temper-engine-smith`'s `kinds.rs` and `calls.rs`), `see`'s addresses
  (`temper-engine-domain-see`), and the proposal card's words
  (`temper-client-view-parts`' `cards/proposal.rs`).

## 3. The engine

The status agent's decisions (`../domain/forge/status-agent.md`, 1) take
the switch first, read by the forge itself as `welcome()` reads kind 20
(`Domain::setting(23, project, 1)`):

- **While off, a look checks nothing for a brief.** In `looked`
  (`temper-engine-domain-forge`'s `status.rs`), a look's check for a run,
  whether from a new sitting, a refresh or a deferral's recheck, is
  skipped while the project's switch is off: no words or findings mark
  are made, no `ProjectFacts` row is made for open findings, no legacy
  deferral is inferred, no run is asked, and the row's `brief_deferred`
  is saved false. Everything else a look does stays as it is today: the
  sitting, `previous`, `seen`, `latest` and the read mark move as
  before, and the subject `status` is marked.
- **The status document** (`../client/forge/records-status.md`, 1): the
  client wire's `ProjectStatus` ends with `status_agent: bool = false`,
  the project's switch as the forge holds it when it makes the view
  (`status_view`). While off, the view's `brief_deferred` is false and
  its `writing` false, whatever the rows hold. A save, removal or reset
  of kind 23 marks the project's subject `status`, so every watch of it
  sees the change at its next delivery (a watch delivers a document that
  differs, jig's `client/domain/contract/watches.md`, 1.2).
- **Turning it off** cancels nothing. A run in flight ends as before,
  and the brief it writes is saved but not drawn while off.
- **Turning it on** starts nothing at once. The next look checks by
  *When*: a deferral saved before the switch went off and never cleared
  by a look while off is rechecked as today. A brief kept from before is
  drawn only where Home's rule finds it new to the sitting
  (`../client/pages/home.md`, 1.1, *The brief*), so a stale one stays
  hidden.

## 4. Home and the Status tab

While a project's `status` delivery says `status_agent` false:

- **Home's mode** (`../client/pages/home.md`, 1.1, *Its mode*) is
  Dashboard, whatever the read mark says or the entry chose, from that
  delivery on, even within an entry. A delivery that turns the switch on
  leaves the entry on Dashboard, and the next entry takes its mode by
  today's rule. Before the first delivery the mode is as today, the
  area's room empty. To begin still takes precedence over either mode.
- **The switch** (*The switch*) is not shown. Its place in the top line
  holds an empty placeholder of its size, `visibility: hidden`, as the
  states not shown keep theirs (*Nothing moves*), with no buttons in it,
  so it takes no press and has no accessible name. The terminal prints
  nothing for it. It is hidden the same way before the first delivery,
  and shown only once a delivery says the switch is on.
- **The top line** (*The top line*) takes only its last form: the day
  and time, then, with a `previous` over a minute old, "your last
  sitting ended SPAN ago". There is no "since this brief" form, no
  "since you read the brief" form, and no Refresh.
- **Its acts are inert:** while off, the root drops a Brief, Dashboard
  or Refresh act on the page, one a stale frame could still send, and
  clears a Refresh's taken sitting (*Refresh*) that a delivery saying
  off overtakes. No `Looked { act: read }` and no `Looked { act:
  refresh }` is sent. The look (*The look*) is sent as today.
- **No brief is drawn:** no points, byline, writing form
  (`../client/pages/home-writing.md`, 1), deferred byline, or *where
  nothing pays* line; and since the list is Dashboard's, no Progress.
  In `parts::home` (`../client/pages/home.md`, 1.3), Home's brief and
  byline show only where the project's switch is on.
- **Home on All projects** (`../client/pages/home-across-projects.md`,
  1) joins the briefs only of projects whose `status` says the switch is
  on. With none, its lede and byline take the forms they take with no
  brief.
- **The TUI's Status tab** (`../client/tui/pages/status.md`, 1)
  draws its headline, Your work in flight and Ended as today, but no
  brief part: no points, byline, writing line, or deferred or unpaid
  line. "Reading PROJECT's brief…" stays as the line before the first
  delivery.
- **Its budget** doesn't change: the switch rides on a document Home
  already watches.

## 5. The Config tab's row

A fourth row of the TUI's Config tab (`../client/tui/pages/config.md`,
1 to 3), after Your dial, for the launchpad's project:

- **Its words:** the name "Status agent", the value "off" or "on", and
  the hint "a brief for each person on PROJECT", PROJECT the project's
  name as Your dial's hint gives it.
- **Read** by the forge's read of the setting, `Read::Setting { kind:
  23, scope: project, number: 1 }`, as How work runs reads kind 6
  (`temper-client-domain-forge`'s `forge/ways.rs`): the first time Config
  shows on the project's launchpad (`boundary::Event::Config`, which
  already opens the dial's document), again each later time Config is
  shown, and after each answer of its act. A value absent or `on` false
  reads off. It opens no `status` watch and sends no `Looked`: the
  status document is the Status tab's, and opening it from Config would
  fix that tab's sitting before the person looks
  (`../client/tui/pages/launchpad.md`, 2, *the Status tab's reads*).
- **Drawn** once its read has answered, and only while `me`'s role on
  the project is owner, the role Rename and Delete project read
  (`../client/view-navigation.md`, 1). A person who isn't an owner sees
  three rows. Its value is the read's, or the asked value while a change
  is out.
- **Changed** by Enter, Space or Right on the row, as Your dial is: the
  root's new act, `Act::SetStatusAgent { project, on }`, sends jig's
  `ChangeSettings { against, items, running: Stays }`, with one item:
  kind 23, scope the project, number 1, edit *set* to
  `StatusAgent { on }`, encoded in temper's codec. `against` is the
  newest revision the person has, from the session's watch of jig's
  settings (`Forge::settings_newest`), or 0 where that watch gives none,
  as it gives none to a party with no role in the deployment. A `stale`
  refusal is sent once more against the revision it names, as How work
  runs' controls do (`../client/pages/settings-workflow.md`, 1, *Its
  acts*). While the change is out, the value is the asked one, dim
  (`tui-hint`), and the row sends nothing more.
- **Answered:** `SettingsChanged` takes the asked value at once, reads
  the setting again and shows the notice "The status agent is on for
  PROJECT." or "The status agent is off for PROJECT.". A refusal other
  than a first `stale`, an unknown answer or a lost one shows "The
  status agent didn't change. Try again." and reads the setting again.
  An answer names the project its act was sent for, so `/project`
  moving the launchpad while a change is out changes neither its notice
  nor the new project's row.
- **The root's act, the TUI's words:** the act and its answer are the
  root's, and the words are the TUI's own (`config.md`, 1, *Its words*).
- **Not To begin's evidence:** the launchpad's test of whether a
  project is configured (`launchpad_configured` in
  `temper-client-domain-pages`' `home.rs`), which takes any changed
  setting of the project's scope, leaves kind 23 out, so turning the
  status agent on doesn't end To begin.

## 6. The playground

The playground keeps the status agent's default, off (the user,
2026-12-07, later that day, replacing the laid switch this section
first held). Its laying writes no kind 23 value, so its project reads
off as any project that never turned it on does, and its Home shows the
Dashboard alone: no brief, no Brief/Dashboard switch, no Refresh (4).
Its laid brief stays laid, unshown while off
(`../protocol/setup/playground-laying.md`, 3.3, *Home's brief*), and
shows if an owner turns the switch on. This leaves the brief on the
arrival's Home in `lived-in-playground.md`, 2.1 and 4, unshown; a later
draft redesigns the arrival on the Dashboard-only Home.

## 7. The two hidden pages

"What temper remembers about you" (`../client/pages/remembered.md`) and
"Telling you" (`../client/pages/told.md`) are hidden by a switch in the
client's code:

- **The switch:** `Unreleased { remembered: bool, told: bool }`, a
  record the client's root holds (`../client/root.md`, 1.1). Its
  constant `Unreleased::NONE` has both false, and the root's
  `domain::new` sets it, so every shell, the web's, the TUI's and
  `temper-box open`'s, runs with both pages hidden. No configuration,
  setting or address turns it on. Each page follows its own flag.
- **The backdoor:** one method, `Domain::release_for_tests(Unreleased)`,
  sets it. Only test crates, `#[cfg(test)]` modules and the gallery tool
  call it. A test in the repository's boundary tests (`tests/boundary/`)
  lists its call sites and fails on any other.
- **The gallery** (`../client/web/gallery.md`), a tool that ships in no
  build, calls the backdoor in the two pages' own samples alone,
  turning on just that page's flag before each Remembered or Told
  sample starts, by day and by night. Their worlds are shared with
  other samples, so the flag belongs to the sample, not to the world.
  This keeps their look reviewable while they are hidden (the user,
  2026-12-07). Every other sample, `rail-person-menu` among them, draws
  the person's menu and the phone's row with both pages hidden, as
  every build does.
- **While a page is hidden:**
  - the person's menu (`../client/view-navigation.md`, 1) leaves out its
    item;
  - the `Accounts` tab's last row on a phone
    (`../client/pages/settings.md`, 1, *Sign out*) leaves out its link;
  - its address is routed as a missing place (`Place::Missing`),
    opening the root page (`../client/root.md`, 1.3), on every way in:
    the start, a `Went` or `Returned` address, and a typed `Act::Go`,
    before any of the page's state opens, so it sends no notes read and
    opens no `devices` watch. Its path stays reserved, never a project's
    name (`../client/web/addresses.md`, 1);
  - the page's code and design stay as they are, to be drawn again when
    the switch turns on.
- **The engine is unchanged:** the client's switch alone, for now (the
  user, 2026-12-07). Ask temper keeps its `remember` tool and its words,
  which still say the person can see and edit what it keeps, and the
  forge keeps `AddDevice`, `RemoveDevice` and its pushes to devices
  already added. The engine still accepts an eligible `AddDevice`
  (`../domain/forge/being-told.md`, 1), but no shipped client sends one
  while Told is hidden. Neither is used on dev.fabrig.ai. Releasing the
  pages brings the two together again.

## 8. Upgrading

No code.

- **The store:** the new record and the `SettingValue` arm are taken by
  a plan derived from the two texts (`skein/docs/design/data/codec/README.md`,
  3 and 5), so the store dev.fabrig.ai holds keeps opening, its dev-store
  fixture test showing it.
- **The client wire** moves with the build: the engine and the bundle
  are deployed together, and a client at another layout is refused at
  its opening, as today (`../protocol/wires.md`, 9). A layout test
  checks that the derived plan reads a `ProjectStatus` without the new
  field as `status_agent` false.
- **dev.fabrig.ai** has every project off after the deploy. Briefs
  already kept stay in the store, unshown while off. The user turns the
  switch on where they want it.
- **Fixtures** that test the status agent at work, its runs, briefs,
  deferrals and Home's Brief mode, set kind 23 on, so that they keep
  testing what they tested.

## 9. Its parts and how to check each

1. **The setting** (2): the existing project read matrix
   (`temper-engine-domain`'s `tests/kinds.rs`) extended with kind 23's
   value and revision reads; a forge settings test for save, read, a
   refused undecodable value, reset back to off, and erasure with the
   project; the settings file's, ctl's and host tools' round trip of
   `project-status-agent`; the proposal card's words; and the codecs'
   drift tests at the new texts.
2. **The engine** (3): forge status tests covering: off, a new sitting,
   a refresh with a read mark, and a deferral's recheck each make no
   words, row or run, and save `brief_deferred` false; a legacy
   deferral isn't inferred while off; on, as today; off then on with no
   look between, the saved deferral rechecked; a run in flight when
   turned off is heard and saved, and the view says off with `writing`
   false; and a save of kind 23 marks `status`. A domain suite story
   covers the whole path: an owner's `ChangeSettings` turns it on and
   the next sitting starts a run, and a member's change is refused.
3. **Home** (4): page tests check, with the switch off, Dashboard
   whatever the read mark or a chosen Brief, the placeholder with no
   buttons, the top line's last form, no brief, inert acts, and All
   projects joining only projects that are on; on → off → on within an
   entry with a kept brief and read mark; and, with it on, today's
   behaviour unchanged. The gallery gains Home with the status agent
   off, by day and by night. Home's budget tests run unchanged.
4. **The TUI** (4 and 5): the Status tab with no brief while off; the
   Config row drawn for an owner and not for a member; its read on
   Config's first and later shows, with no `status` watch and no
   `Looked`; the `ChangeSettings` it sends, against the newest revision
   and against 0 with no settings watch, a `stale` sent once more; the
   notices for an answer and a refusal, and both while `/project` moves;
   and To begin unchanged by kind 23. Goldens at 80x24, light and dark,
   for the row on and off.
5. **The playground** (6): the laid world reads kind 23 off, its status
   document saying `status_agent` false, and the arrival's stories, in
   the engine's world and the browser's, see Home on the Dashboard with
   no brief and no switch.
6. **The two pages** (7): with each flag off, the menu and the phone's
   row leave out its item, and its address opens the root page by every
   way in, with no read or watch of the page's; with it on, the existing
   tests of both pages (`temper/tests/client`'s `remembered_page.rs`
   among them) pass as they are. The boundary test checks the
   backdoor's call sites. The gallery's `rail-person-menu` test, which
   asks for both links today, checks that both are absent, and the two
   pages' samples still draw with their own flag on. The browser tier's
   `browser_sign_in.rs` checks the open menu without either item: it is
   written and compiled, and runs after landing.

## 10. What doesn't change

The status agent's run, words, funding and kept briefs
(`../domain/forge/status-agent.md`, 1) while the switch is on; the dial
and Decided for you; standing roles; the Remembered and Told pages'
own design, and the engine's side of both; and the TUI's Thinking,
Theme and Your dial rows.

## 11. Open questions

None: the user settled each on 2026-12-07.
