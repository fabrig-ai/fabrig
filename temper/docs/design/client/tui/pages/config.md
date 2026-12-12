# The launchpad's Config tab

The person's terminal preferences, one per row, on the launchpad's
fifth tab, after Status (`launchpad.md`, 1, *The tab row*): the user's
request of 2026-12-05, "a Config tab, which we will then use for other
things too, where you can set your preference", first for whether the
agent's thinking shows in a conversation (`thinking.md`), and the theme
`/theme` chooses; and, from the user's request of the same day, "I'd
like to add to Config the autonomy dial (hands-on, as-set, hands-off)",
the person's dial on the project, which unlike the other two is theirs
on the engine (3); and, from the user's request of 2026-12-07, "the
switch to turn it on should be in the Config tab of the TUI (and none
in the web UI)", the project's status agent, a setting of the project
its owners change (4). Every frame below is illustrative.

## 1. The tab

Illustrative, at 100 columns, the list holding the focus on its first
row:

```
 Chats 4   Needs you 1   Team 1   Status   Config                                     Tab switches
                                           ──────
   Thinking     hidden                           what the agent thinks, before its words
   Theme        auto                             light or dark, or as your terminal says
   Your dial    as set                                      how much agents ask you
   Status agent off                  a brief in the Home page and in the TUI Status
   Run confinement off                                            applies to new runs
```

- **Its name,** "Config", the TUI's own word, the tab row's last, with
  no count (`launchpad.md`, 1, *The tab row*). `5` opens it as `1` to
  `4` open the others, `4` while Team isn't drawn, and Tab after Status reaches it, Chats coming
  after it (`keys.md`, 2).
- **Its rows,** one per preference, in this order, each an item of the
  tab's list as every tab's rows are (`launchpad.md`, 1, *Their rows*),
  the row picked in the picked paint, with three columns aligned down
  the tab: its name (`tui-name`), its value, and a one-line hint of what
  it changes (`tui-hint`), last, at the row's end, cut at a word with
  "…" where the row would not hold it, and left out where not one word
  of it fits:
  - *Thinking:* "hidden", the default, or "shown in the conversation";
    its hint "what the agent thinks, before its words".
  - *Theme:* "auto", "light" or "dark", the choice `/theme` makes
    (`README.md`, 2, *`/theme`*), which stays; its hint "light or dark,
    or as your terminal says".
  - *Your dial:* "hands-on", "as set" or "hands-off", the person's dial
    on the launchpad's project (3); its hint "how much agents ask you".
    While its request is out (3) the value is dim (`tui-hint`). The row
    is drawn only while the dial's document is delivered: not while it
    is unread, refused or ended, as the browser's select is not
    (`../../pages/settings-workflow.md`, 1, *Its rows*), so the tab draws
    two rows then.
  - *Status agent:* "off" or "on", the project's status agent on the
    launchpad's project (4); its hint "a brief in the Home page and in
    the TUI Status". While its change is out (4) the value is dim
    (`tui-hint`). The row is drawn only once its read has answered, and
    only while `me`'s role on the project is owner, the role Rename and
    Delete project read (`../../view-navigation.md`, 1).
  - *Run confinement:* "off" or "on" for the selected project (5).
    Its hint is "applies to new runs". The row appears for deployment
    owners once the policy is read. The pending value is dim.
- **Its words** are the TUI's own (`README.md`, *Its words*): no view
  says them.
- **Nothing to read:** Thinking and Theme draw the TUI's own state, so
  the tab stands at once, with no "Reading" line, and the notes follow
  it as on every tab (`launchpad.md`, 7); Your dial joins them as its
  document arrives. Status agent and Run confinement join as their
  reads answer, each with no line of its own meanwhile.

## 2. Changing a preference

- **Enter or Space** on a row, while the list holds the focus, changes
  that row's preference to its next value, and the row says it in the
  same frame: Thinking "hidden" and "shown in the conversation" in
  turn; Theme "auto", "light", "dark", then "auto" again; Your dial as
  3 says, Status agent as 4 says, and Run confinement as 5 says. Right does
  what Enter does, as on every row (`keys.md`, 2). Up, Down and the
  list's other keys move as on every tab; no other key acts on a
  Config row.
- **Applied at once:** a theme taken here is the theme `/theme` takes,
  the root's look and the screen redrawn in it (`../theme.md`, 4), with
  no notice, since the row says it; thinking shown or hidden changes
  every conversation the TUI draws from its next frame (`thinking.md`).
- **Kept as the theme is kept** (`../theme.md`, 4, *Kept in the TUI's
  small store* and *Written*; `../journeys.md`'s `save` line): each
  preference is a record of the TUI's small store, written alone when
  it changes, read at the TUI's start and carried to a new engine's
  directory with the theme (`../directory.md`, 1, *The theme stays the
  person's*). Thinking's record is `thinking`
  (`temper_client_tui::THINKING_KEY`), its bytes `shown` or `hidden`;
  one absent or unreadable reads as hidden. The theme's is the record
  `/theme` writes.
- **The TUI's state** holds each preference for its run, read from the
  records at start: `Tui::thinking_shown()` says whether thinking
  shows, beside the theme chosen it already holds.

## 3. Your dial

The person's autonomy dial on a project (`../../../draft/autonomy-dial.md`,
4 and 6; `../../../domain/forge/attention.md`, 4), the same setting the
browser's "Your dial" select sets (`../../pages/settings-workflow.md`, 1,
*Its rows*), read and written in the terminal as there:

- **Whose:** the person's, on the engine, where Thinking and Theme are
  the terminal's. A change made on the web shows on the row as the
  document changes. With several projects the dial is for the
  launchpad's project (`launchpad.md`, 2, *Its project*), and `/project`
  shows the next project's.
- **Read** from the person's `dial` document, the client wire's
  `Watch::Dial` in the person's own scope, one document holding every
  project's row (`../../forge/records.md`, 6), the launchpad's own
  read (`launchpad.md`, 2, *Beside them*). The value is the shared
  `pages::how::dial` of the document and the project, "as set" where
  the project has no row; while a write is out, the position it asks.
- **Changed** by Enter, Space or Right on the row: the root's
  `Act::SetDial { project, position }`, which sends the client wire's
  `SetDial`, the position the next in the dial's order, round from
  "hands-off" to "hands-on" ("hands-on", "as set", "hands-off"). The
  row's value is the asked position, dim (`tui-hint`), while its
  request is out; Enter on it then sends nothing more.
- **Answered:** the notice (`README.md`, 1, *The notice*) "Your dial
  on PROJECT is POSITION.", POSITION the row's word, so "Your dial on
  fabrig is hands-off."; refused, unknown or lost, "Your dial didn't
  change. Try again.", and the row back at the document's position.
  The row then follows the document, which the engine delivers again
  as the dial moves (`../../../domain/forge/attention.md`, 4).
- **The root's,** shared with the browser: the act is taken on the
  launchpad as on the settings page, and the answer's words are the
  TUI's own, from the root's answer of the act, as the browser's toast
  is (`../../pages/settings-workflow.md`, 1, *Its rows*).

## 4. The status agent

The project's status agent (`../../../protocol/configuration/settings-kinds.md`,
1, kind 23): whether the status agent writes a brief for each person on
the project. It is the project's, decided by its owners, and this row
is the one control drawn for it; the web draws none
(`../../../draft/optional-features.md`, 5):

- **Whose:** the launchpad's project's (`launchpad.md`, 2, *Its
  project*), as Your dial's; `/project` shows the next project's.
- **Read** by the forge's `Read::Setting` of kind 23, the project's
  scope, number 1. The project-scoped read needs no deployment role.
  It is sent the first time Config shows on the project's launchpad
  (`boundary::Event::Config`, which opens Your dial's document too),
  again each later time Config is shown, and after each answer of its
  act. An answer with no value, or with `on` false, reads off. It
  opens no `status` watch and sends no `Looked`: the status
  document is the Status tab's, and opening it from Config would fix
  that tab's sitting before the person looks (`launchpad.md`, 2, *the
  Status tab's reads*).
- **Changed** by Enter, Space or Right on the row: the root's act
  `Act::SetStatusAgent { project, on }`, `on` the row's other value,
  sends jig's `ChangeSettings { against, items, running: Stays }` with
  one item: kind 23, scope the project, number 1, its edit a set to
  `StatusAgent { on }` encoded in temper's codec. `against` is the
  newest revision the person has, from the session's watch of jig's
  settings, or 0 where that watch gives none, as it gives none to a
  party with no role in the deployment. A `stale` refusal is sent once
  more, against the revision it names. While the change is out the
  row's value is the asked one, dim, and Enter on it sends nothing more.
- **Answered:** `SettingsChanged` takes the asked value at once, reads
  the setting again and shows the notice (`README.md`, 1, *The notice*)
  "The status agent is on for PROJECT." or "The status agent is off for
  PROJECT."; a refusal other than a first `stale`, an unknown answer or
  a lost one shows "The status agent didn't change. Try again." and
  reads the setting again. An answer names the project its act was sent
  for, so `/project` moving the launchpad while a change is out changes
  neither its notice's PROJECT nor the new project's row.
- **The root's act, the TUI's words,** as Your dial's (3): the act and
  its answer are the root's, and the words are the TUI's own (1, *Its
  words*).
- **Not To begin's evidence:** the launchpad takes a setting of the
  project's scope that has changed as a sign the project is
  configured, which ends its To begin (`../../pages/home-to-begin.md`);
  kind 23 is left out of that test, so turning the status agent on
  doesn't end To begin.

## 5. Run confinement

A deployment owner can require confinement for new assignments in the
selected project. Config reads the deployment's `run-confinement` policy
(`../../../protocol/configuration/settings-kinds.md`, 1) and shows whether
it includes that project. The switch is available in the terminal.

On Enter, Space or Right, the client adds or removes the selected
project and preserves every other active entry. It leaves out inactive
projects identified by the read. It sends a revision-checked settings
edit. If that revision is stale, it reads the policy again and applies
the same requested value to the fresh list once. The request keeps the
project it was sent for if the person switches projects while it is out.
The terminal reports the confirmed value or that the change did not go
through, then refreshes the policy. Assigned attempts keep their mode.

## 6. Open questions

- **More preferences** come as rows, in the order the person meets them.
