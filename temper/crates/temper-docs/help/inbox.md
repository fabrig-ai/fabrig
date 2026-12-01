# The inbox

Kind: concept

An inbox read lists what waits on your party, standing offers from unattended chats on the first page, and the results and replies your party has not read.

## What it is

- **Needs** wait for your party to act, a line each:
  - a question a task asked you, `TASK · question N`, its task and the
    question's number, then its words (cut and marked past what the
    line holds, with `read whole:`, the call that reads them whole) and
    `answer:`, the call that answers it;
  - a proposal waiting for your decision, `PROPOSAL · proposal`, such
    as `t41/3 · proposal` (temper help proposal);
  - an escalation, a held task waiting for you to decide its hold,
    `TASK · escalation`;
  - a person task, a task whose executor is you, `TASK · person task`, followed by `read: task show TASK` for its
    contract, revision and offered acts.
- **Standing offers** from your unattended chats follow the needs on the
  first page only, each with the `task accept` line that takes it.
- **Updates** are news your party has not read: a result,
  `TASK · result`, and a reply in a conversation, `TASK · task`.
- **Its order:** needs, then standing offers on the first page only,
  then updates. A page of needs or updates holds at most 32 rows, not
  counting offers, and ends with the call that reads on, or `no more`.
- **Its counts:** `me` prints how many of each need wait on you, and
  how many updates.

## How it changes

- **A need leaves** once it is met: a question once answered, a
  proposal once decided or withdrawn, an escalation once decided, a
  person task once its person no longer has it.
- **An update's unread state** is the engine's: reading the inbox
  with ctl does not change it.

## What temper guarantees

- **Needs first:** the first page's standing offers follow its needs
  and precede its updates. No update is listed before every need has
  been.
- **One wait for needs and updates:** the inbox read whole prints a
  digest, and a wait on the inbox covers needs and updates alike
  (temper help ctl). `me` waits on needs alone: an unread update does
  not end a wait of `me` for `waiting`.
- **Each need is one subject's:** its line names the task or proposal
  whose read lists the acts that meet it.
- **Every question is answerable:** a question's words past what a read
  holds are cut at a character and marked as cut; read them whole in
  the asking task's activity (`task activity TASK`), and answer it with
  `task answer` as any other.

## Acting on it

- **ctl:** `inbox` lists it, whole or narrowed to one project, one kind
  or one goal's tree. The kinds are
  `--kind questions|proposals|escalations|person-tasks|results|replies|offers`.
  `--kind offers` prints only the standing offers; add `--root TASK` to
  keep only that chat's offers. See `temper help ctl-inbox`.
  `me` counts needs and updates. Act on each need through its subject:
  `task show` on a task lists its acts, among them `task
  answer` for a question and `task decide` for an escalation; `proposal
  show` and `proposal decide` for a proposal. A person task has a separate
  revisioned answer: take role-addressed work with `task take TASK`,
  then answer its shown choice with `task answer TASK --rev REV CHOICE
  TEXT`, or its words with `task answer TASK --rev REV TEXT`.
  `task hand-back TASK` returns a claim to the role. Read `help task
  answer` for approval and cannot-do forms. Pass up what waits on you:
  a person task with `task amend TASK --to-party PARTY REASON` (or
  `--to-role ROLE`), where you may amend it: its requester and those
  above it, the project's owners and maintainers, or a role whose
  policy allows amending. Pass up an escalation with `task decide TASK
  --hold REV pass-up`.
- **temper's runs** have no inbox: what waits on a run reaches it at
  its turns, as its rules for waking say (temper help task).

## Limits

For the configuration members that need a restart, read `temper help configuration`.

- temper does not let ctl mark an update seen: `inbox seen` is no
  tool, and a seen act prints `(no tool)`.
- A narrowed or continued read prints no digest: wait on the inbox
  read whole.
- A reply prints as its task, `TASK · task`, without the message it
  holds: read it with `chat show` or `task show`.
