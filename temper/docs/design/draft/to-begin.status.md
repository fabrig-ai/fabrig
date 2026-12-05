# to-begin: status

2026-12-05. Where the design lags or departs from [to-begin.md](to-begin.md).

- **Design departs:**
  - 1, 2: Needs you and Chats with content while To begin shows:
    `../client/pages/README.md` leaves both sections out until the card
    goes, even with a chat started elsewhere, by the user's later look
    request `to-begin-two-steps`, 2026-11-07. The code still draws
    nonempty sections; that gap is `../client/pages/README.status.md`'s.
  - 3: the repository step's "Adopt a repository": `../client/pages/README.md`: on an owned or managed Forgejo with none to adopt it is "Add a repository", with "Make an empty one" and "Copy a public one", and it says each copy while they run (the request of ui-welcome, 2026-11-05).
  - 2: "Connected and the landing's line wait for "To begin" to go": `../client/pages/README.md`: Home has no Connected at all, the user's decision in the look request `home-drops-connected`; the landing's line waits for To begin to go, as here.
  - 3: "By queue" and "By turn": `../client/pages/README.md`: the second step names no way of landing on any project, since no client is given a project's `by`; `../client/README.md`, section 5 there holds the question.
  - 3: for an adopted repository the line is "temper can change its code now.", without claiming that CI ran, which the forge rows cannot back (`../client/pages/home-to-begin.md`, 1).
  - 3: step 2's act, "to the adoption form": `../client/pages/README.md`: with a first repository to adopt, "Adopt" sends that adoption at once and the form holds the others, since the look request `project-home-onboarding` gives a step one act; decided by the cut `look-round-4`, for the user to confirm.
  - 4: "A refresh, a restart of the engine or another device computes the same": `../client/pages/README.md`: an adoption under way and its refusal are the session's, so elsewhere the second step reads as a first repository to adopt until the rows say it is in, since no client is given them; decided by the cut `look-round-3`, for the user to confirm.
  - 5: "erased with its project or its party": `../protocol/store.md`, section 2 erases a `Dismissed` row with its project alone, because jig erases no party and tells a connector of none, so there is nothing to erase it with; decided by the cut `to-begin-store`, for the user to confirm (`../protocol/store.md`, section 7).
  - 3 and 5: the order is repository, Start a chat, Choose how work runs. A personal non-Ask chat, live or ended, completes Start a chat; ways from the project or kept or written on How work runs complete Choose how work runs. New chat and How work runs stay available after Skip (`../client/pages/home-to-begin.md`, 1). Free’s design of 2026-11-30, brought up to main on 2026-12-05.
- **Open:**
  - 7: every new project with steps left shows "To begin", or the welcome's alone. For now, the draft's default: every project with steps left (`../client/pages/README.md`).
