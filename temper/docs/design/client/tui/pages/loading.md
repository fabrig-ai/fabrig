# Loading said

What a TUI screen says while what it would show is still being read,
so that a slow link never leaves a screen empty and seemingly stuck:
the line's form, its time and its failure (1), and which screens say
one (2). Written from the user's finding of 2026-12-06, from two
recordings on their slow link (round trips of 0.5 to 2 s): "when the
launchpad is loading the chat list at startup on a slow connection like
mine, the screen seems empty and stuck. Can we add some loading
indicator? Same problem when opening a chat". "Loading the diff"
(`copy.md`, 10) was the first such line, and its form is the one kept
here.

## 1. The line

- **One line where the thing will stand:** a screen, or a part of one,
  that has nothing to show while its read is out says what it waits for
  in one line in `tui-hint`, in the place what it waits for will take,
  and nothing else there: its words, then "…", "Reading chats…". Words
  that would frame what has not come, a list's head or its hint, wait
  with it, since they would claim a list with nothing in it
  (`../../pages/README.md`, 4).
- **Its time:** from a second after its wait began, "WORDS · TIME", the
  "…" dropped, "Reading chats · 3 s", TIME in the run's words for a time
  (`working-row.md`, 1, *Its time*): whole seconds from "1 s" under a
  minute, then whole minutes. When the wait began is each screen's
  (section 2), kept by the TUI's state for the run or the page, as the
  diff's is; nothing is stored. Why a time: a line that never changes
  reads as stuck as an empty screen, and a count that rises each second
  says that the TUI is alive and how long the link has taken. No bar:
  the terminal holds nothing of a read's answer until it is whole
  (`copy.md`, 10, *No bar*).
- **Its tick:** while the line stands, the view ticks at each whole
  second since its wait began, and at no other time for it.
- **Its failure:** where its read has ended for good without its value
  (refused, too large, its object unknown or gone), "Couldn't WORDS."
  stands in its place (`tui-hint`), with no time, until a later read
  answers. A read that fails for a while, the link down among them,
  keeps the line and its time: the quiet line's link state says why
  (`README.md`, *The link's state*).
- **Gone with the answer:** what was waited for takes the line's place
  in the frame its read answers.
- **Its words** are the TUI's own phrases (`README.md`, *Its words*),
  each with its "…" form, its time form and its failure.

## 2. Each screen

Every screen from the TUI's launch to a drawn list, as the user asked
them checked on a slow link, and each opening of a conversation:

- **Before `me`:** "Connecting to PLACE" (`launchpad.md`, 1, *Before a
  project*), the link's state "Connecting".
- **Signing in at a name:** "Asking temper for a code…" until the engine
  answers (`sign-in.md`, 3, *The one click's lines*).
- **In front of a box:** the starting screen's steps
  (`../box-startup.md`).
- **The launchpad's start:** "Reading PROJECT…", for at most 3 s
  (`launchpad.md`, 2, *Drawn together at the start*). That wait and the
  rule that the tabs are drawn together stay.
- **A tab still reading,** after the start's wait: a tab whose part of
  the start's reads (`launchpad.md`, 2, *The start's reads*) has not
  answered, and that has nothing yet to show, says so in its body, the
  line alone, with no blank row before it, as the tab's first line
  would stand, in place of any words that would call it empty. Rows
  its answered reads already give stand as before, with no line. The
  line: "Reading chats…" on Chats, "Reading what needs you…" on Needs
  you; "Couldn't read chats." and "Couldn't read what needs you." after
  a lasting failure; a part whose watch the client refused as too large
  draws that refusal's notice and its details instead
  (`../../view.md`, 4), and the tab says no "Couldn't WORDS." beside
  them. Chats waits on its live list's first window, Needs you on the
  project's needs and the forge's approvals with each listed need's
  asking task. Each part is drawn as its read answers, as before; the
  tab's count comes with it (`launchpad.md`, 1, *The tab row*).
  - *Team has no such line:* it is drawn only once its roles' watch has
    answered with a role, or the person holds an area (`launchpad.md`,
    7, *Team*), so it always has a row to show; its roles' Nows, the
    project's document and the findings document fill those rows as
    they answer, with no line.
  - *Its time* counts from the first frame that drew the project's
    launchpad in the run, "Reading PROJECT…" among them, so that a tab
    says how long the person has waited for it and changing tabs never
    starts it again: at the start's wait's end, a tab still reading says
    "· 3 s" or more.
  - *The Status tab's* "Reading PROJECT's brief…" (`status.md`, 1,
    *While it reads*) takes its time in the same form, "Reading PROJECT's
    brief · 3 s", from the first frame that drew the tab on that project,
    when its reads open.
  - *Not said:* Config's rows stand before its dial is read
    (`config.md`), and the list of projects names them before their
    reads answer (`projects.md`, 1), so neither has nothing to show.
  - *The domain says it:* for each of Chats and Needs you,
    whether its part of the start's reads is out, answered, or ended for
    good without its value, read from the same reads as
    `pages::launchpad::answered`, whose meaning stays, so that the TUI
    reads no read's internals and no clock.
- **A conversation's opening:** "Loading the conversation…" until its
  first lines are drawn, "Couldn't load the conversation." after a
  lasting failure (`chat.md`, 1, *Before its first lines*); a talk's
  conversation is drawn as a chat's (`talk.md`, 1, *The conversation*).
  Its time counts from the first frame the page drew.
- **Earlier and newer lines:** "Loading earlier turns…" above what has
  come (`chat.md`, 1, *Loading earlier turns…*), and a kept chat's
  catch-up on the working row (`working-row.md`, 1, *While a kept chat
  catches up*), each with no time: lines stand beside them.
- **A turn's diff:** "Loading the diff…" (`copy.md`, 10, *Loading the
  diff*).

## 3. Later

- **A time on the start's own lines,** "Connecting to PLACE" and
  "Reading PROJECT…": each says what it waits for already, and the
  second stands 3 s at most. A time joins them where a recording shows
  one standing long.
