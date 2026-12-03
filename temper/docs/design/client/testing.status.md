# testing: status

2026-12-03. Where the tree's code lags or departs from [testing.md](testing.md).

- **Not yet:** 5, *What a client receives*: the joint world's live call input and call being written, and their round trips [in flight: change 31479]
- **Not yet:** 5, *What a client receives*: the joint world's task text read in pieces, and its round trip [in flight: change 31481]
- **Not yet:** 5, *What a client receives*: the joint world's circle of seventeen tasks, and the refusals' round trips [in flight: change 31483]
- **Not yet:** 5, *What a client receives*: the round trips of contracts and results [in flight: change 31489]
- **Not yet:** 5, *What a client receives*: the round trips of a person's proposals [in flight: change 31491]
- **Not yet:** 5, *What a client receives*: the round trips of authorities and holds [in flight: change 31493]
- **Not yet:** 5, *What a client receives*: the round trips of settings and models [in flight: change 31495]
- **Not yet:** 5, *What a client receives*: the round trips of the small window's bodies [in flight: change 31497]
- **Not yet:** 5, *What a client receives*: the round trip of an adopted branch's rules [in flight: change 31499]
- **Not yet:** 5, *What a client receives*: the check [in flight: change 31502]


- **Not yet:** the whole document: a walk from the sheet through planning, a live report and
  delegate tasks, Pause, Resume, a message and Close, which the request
  `ui-goal-page` of 2026-11-05 asks of the browser tier and of a box. The
  view holds Goals' link to `/chats` (`the_link_shows_with_a_tracked_template`),
  and the joint world's story reaches an
  ended goal's report from its chat through Home's Goals link and its Goals row
  (`tests/client/tests/suite/task.rs`, `a_chats_goal_shows_its_report_from_its_goals_row`). The fake
  box's model (`temper-fake/src/backends.rs`, `model_document`) writes a report
  only for the first chat's goal, task 2, and has it ask, wait or finish with no
  delegates, so it can show no planning and no delegate task: the journey
  `chat-draft` walks a chat's sheet to that goal's page and back to the chat alone.
  The request `ui-final-walk` of 2026-11-05 walked a live report, Pause, Resume and
  Close there by hand, which no test keeps. Of Ask temper, that model scripts
  one proposal, the cue "Show drafts and goals for this project.", and no document,
  and it has no hold of temper's own, so the gallery alone draws those states.
- **Not yet:** the whole document: the renders the request `ui-away` of 2026-11-05 asks,
  `home.html`'s away state beside the client's at 1440, 1000 and 420 wide, the
  switch on and off at each and toasts open. They are saved on a builder, outside
  the repository, so what they show is unknown here; the gallery holds their
  states (`web/gallery.md`, 2).
- **Not yet:** 
  the Board address and reordering remains `engine.status.md` (Not yet).
   the project-only settings-role gap remains `pages/settings.status.md`, 2.
   the Home settings-tab links remain `pages/settings.status.md`, 2.
  `pages/README.md`, *Goals*: the empty Goals-page gap remains `pages/work.status.md`, 1.
   the Forget request remains `forge/records.status.md` (Not yet).
  `pages/README.md`, *Ready*: the unhandled Ready endings remain `pages/welcome.status.md`, 1.
   the plan's first-use card remains `pages/accounts-words.status.md`, 1.
  `pages/README.md`, The welcome:
  the welcome role-scope gap remains `pages/welcome.status.md`, 1.
  the unfinished-forge name remains `forge/records.status.md` (Not yet). the restarted GitHub setup continuation remains `forge/records.status.md` (Not yet).
   the App-not-installed reason remains `forge/family.status.md`, 6.
- **Design departs:** `pages/README.md` and `pages/settings.md`, section 2 and `testing.md`, from the request `ui-walk-large` of 2026-11-06:
  -  a proposal of settings shows in the Needs you of a project's owner who also
    owns the deployment, those who can decide it, by that plan's cut: a project's owner
    alone has no row of it (jig's `domain/engine/settings-proposals.md`, 1, and its status).
  - the whole document: that request's browser walk was made by hand, at 1440 and 420 on fresh fake
    boxes, its driver thrown away as that plan's cut has it, so no test keeps it. The
    client's world holds the card, count and Accept (its story of Ask temper's
    proposal of a project's ways reaching its Needs you and its rail), and
    the joint world a person's plan's return
    (`tests/client/tests/suite/status.rs`,
    `a_plans_project_has_its_brief_on_a_return_past_the_sitting`), past the sitting
    on the world's clock advanced by 31 minutes.
