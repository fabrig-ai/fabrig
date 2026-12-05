# The TUI's other projects

How the launchpad, one project's (`launchpad.md`, 2, *Its project*),
reaches the person's other projects: `/project`, its list and the reads
it holds while it stands. Their needs are one line under the
launchpad's Needs you (`launchpad.md`, 5, *Other projects' needs*).

## 1. Another project, `/project`

The user's word of 2026-12-02, "we could have a /project command": the
TUI's own command, offered on the launchpad with a project while `me`
names two projects or more (`README.md`, 2, *The TUI's own commands*),
its words "Open another project". It takes words, as `/talk` does.

- *Its list,* the picker and the names' completion at once:
  `/project` pressed, or sent alone, leaves "/project " in the box,
  its caret at the end, and while the box's words begin with
  "/project " the list stands under the box in the quiet line's place
  (`tui-list`), an options menu after the box named "Projects", with
  no head, as the commands' list is (`README.md`, 2, *The list*):
  `me`'s projects in `me`'s order, the root's left out as `/chats`
  leaves out the open chat, each item named "/project NAME"
  (`tui-command`), so that completing it fills the box, and, as its
  words (`tui-option`), its open needs, "2 need you" as the quiet line
  says a count (`launchpad.md`, 2, *Other projects' needs*), left out
  at none, then, after " · ", its last activity
  (`pages::launchpad::activity`) in the view's *dated* form
  (`../../view.md`, 6), "today 08:12", "Fri 18:40", or "nothing yet"
  where its status holds none, left out until its status is read. The
  words after "/project " match the projects whose names begin with
  them, ASCII letters' case aside, the first active, the rest kept in
  their places, disabled and faint, as the commands' list keeps them.
  While it stands the box keeps the focus: Up and Down move the active
  project among those that match, Tab completes its name (skein's
  `ui/screen.md`, 6.2), Enter takes it, Esc closes the list and clears
  the words, and words that no longer begin with "/project " close it.
  Pressed, "/project " is left in the box, where `/talk` pressed clears
  it: the list stands under it, so the name never reads as doing
  nothing, which `tui-20` refused (`README.md`, 2, *Not yet started*),
  and one list is both the picker and the completion.
- *Taking one,* Enter on the list or `/project WORDS` sent whole: the
  root goes to `Home { project }` of the first project the words
  match, `Act::Go`, the box cleared, and the launchpad is that
  project's, its tab row and Chats drawn as their reads answer
  (`launchpad.md`, 2, *Drawn together at the start*: the start's wait
  never begins again), on Chats with nothing picked (`launchpad.md`,
  7, *Coming back*). With none matching, the notice "No other project
  is named WORDS · /project lists them" (`README.md`, 1, *The notice*),
  and the box keeps its words, as `/talk WORDS`'s does.
- *Its reads:* the host gives the root `boundary::Event::Projects {
  open: true }` in the report after which the list first stands, and
  `open: false` in the one after which it no longer does, leaving the
  launchpad among them. While it stands, as the last `Projects { open
  }` says, the root reads the other projects' statuses: the subject
  `status` of each of `me`'s projects but the root's, the first
  `all_home::ACROSS` of them in `me`'s order, watched as Home on All
  projects watches them (`../../pages/home-across-projects.md`, 1, *Its
  reads*), but with no `Looked`. The list says when each was last
  active and shows no brief, and a look moves the project's `previous`
  and `seen`, so one sent from the list would have that project's
  Home, opened from it, count what landed from the list's glance
  rather than from the person's last look there. `open: false` leaves
  them, and a Home entered while the list stands reads them again.
- *Its state:* none of `Tui`'s: the box's words say whether it stands,
  and the host keeps whether it last told the root it was open.

## 2. Open questions

- **`/project` on a chat or a talk** (1): offered on the launchpad
  alone, whose project it is, and whose Home reads the list's statuses.
  Default: `/new` first, then `/project`.
