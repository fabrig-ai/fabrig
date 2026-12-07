# Home with the status agent off

What a project's Home, Home on All projects and the TUI's Status tab draw
while the project's status agent is off: no brief, Home on Dashboard
alone (`../../draft/optional-features.md`, 4). The user, 2026-12-07:
"in case it's off the Home page in the web UI should always render the
dashboard". The switch is the project's settings kind 23
(`../../protocol/configuration/settings-kinds.md`, 1), off where it has
no value, and each page learns it from the document it already watches,
`status`'s `status_agent` (`../forge/records-status.md`, 1), so its budget
doesn't change.

## 1. Home with the status agent off

While a project's `status` delivery says `status_agent` false, its Home
(`home.md`, 1.1), To begin gone, draws as below. To begin still takes
precedence over either mode.

- **Its mode** (`home.md`, 1.1, *Its mode*) is Dashboard, whatever the
  read mark says or the entry chose, from that delivery on, even within
  an entry. A delivery that turns the switch on leaves the entry on
  Dashboard, and the next entry takes its mode by *Its mode*'s rule.
  Before an entry's first delivery the mode is as *Its mode* says, the
  area's room empty.
- **The switch** (`home.md`, 1.1, *The switch*) is not shown. Its place
  in the top line holds an empty placeholder of its size,
  `visibility: hidden`, as the states not shown keep theirs (*Nothing
  moves*), with no buttons in it, so it takes no press and has no
  accessible name; the terminal prints nothing for it. It is hidden the
  same way before an entry's first delivery, and shown only once a
  delivery says the switch is on.
- **The top line** (`home.md`, 1.1, *The top line*) takes only its last
  form: the day and time, then, with a `previous` over a minute old,
  "your last sitting ended SPAN ago". It has no "since this brief" form,
  no "since you read the brief" form, and no Refresh.
- **Its acts are inert:** the root drops a Brief, Dashboard or Refresh
  act on the page, one a stale frame could still send, and clears a
  Refresh's taken sitting (`home.md`, 1.1, *Refresh*) that a delivery
  saying off overtakes, so the kept sitting is again the entry's first
  delivery's. No `Looked { act: read }` and no `Looked { act: refresh }`
  is sent. The look (*The look*) is sent as on any Home.
- **No brief is drawn:** no points, byline, writing form
  (`home-writing.md`, 1), deferred byline or *where nothing pays* line,
  and, since the list is Dashboard's, no Progress. In `parts::home`
  (`home.md`, 1.3) Home's brief and byline show only where the project's
  switch is on, and Dashboard's tiles, Work sections, Chats, the foot and
  the Ask temper line are drawn as on any Dashboard.
- **On, off and on again** within an entry: a delivery saying off takes
  Dashboard and hides the switch at once, the read mark and any brief
  kept as the document holds them; one saying on again shows the switch
  with the entry still on Dashboard, and the brief, if new to the
  sitting, is Brief's to show once the person chooses it. The status
  agent's own rules for a brief kept from before the switch went off are
  the engine's (`../../domain/forge/status-agent.md`, 2), and Home's
  rule for a brief new to the sitting (*The brief*) keeps a stale one
  hidden.

## 2. Home on All projects

Home on All projects (`home-across-projects.md`, 1) joins the briefs
only of projects whose `status` says `status_agent` true. With none,
its lede and byline take the forms they take with no brief. A project
that is off still counts in every other part of the page.

## 3. The TUI's Status tab

The TUI's Status tab (`../tui/pages/status.md`, 1), while the
project's `status` says `status_agent` false, draws its headline, Your
work in flight and Ended as with the switch on, but no brief part: no
points, byline, writing line, or deferred or unpaid line. "Reading
PROJECT's brief…" stays as its line before the first delivery.

## 4. Open questions

- **A control on the web:** the switch has none there by the user's
  request of 2026-12-07; a proposal card names it in words
  (`settings-proposals.md`, 1), and the TUI's Config tab is its one
  control (`../tui/pages/config.md`, 4).
