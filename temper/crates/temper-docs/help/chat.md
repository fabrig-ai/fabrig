# Chats

Kind: concept

A chat is a conversation between a party and an agent in a project: an untracked task of the label chat, which replies and parks between messages.

## What it is

- **A chat is a task** labelled `chat` that keeps its transcript. A chat
  with a copy uses the project's chat recipe. A chat without a copy uses
  a template, which gives it a charter and a budget rule and may name a
  model choice.
- **Its models:** a chat's charter resumes its runs, so it uses one
  phase. Its sub-agents come from its charter unless its choice names a
  sub-agent list.
- **Ask temper,** template 5 under charter 11 in the stock, explains temper
  and this project's settings, and turns how you describe your work into
  a proposal of settings. Describe it in your words, paste a text, or
  name a document in an adopted
  repository. The agent reads the settings and asks one question at a
  time until it can propose. What temper must enforce becomes settings;
  what agents must follow stays in their instructions or in documents
  their charters name. An owner decides the proposal; the agent changes
  nothing itself (temper help settings).
- **A chat with a copy** uses charter 17 in the stock. It can write drafts
  and make edits in that copy, then offer a way for you to accept. To
  design a piece of work, ask it to write a draft. The old design-session
  template is no longer offered; a session that ended still reads as a chat.
- **Shell commands:** stock copy chats inherit the coding charter's shell
  access, enabled by default. They can run builds and tests. An unconfined
  run's commands have the worker account's access; projects on the
  `run-confinement` list require confinement for new assignments.
- **After an upgrade:** send another message in the same chat. Its next
  run picks up the new settings if its charter and model are still
  offered. A run already in progress keeps the tools it started with
  (temper help configure, step 5).
- **A failed settings proposal** creates no proposal to accept. Its activity
  summary says "failed to propose a change" and counts failed attempts
  separately from successful proposals; expand the activity to read the refusal.
- **Its conversation** is what `chat show` reads. The page with its start
  opens with the chat's asked words, then each turn's words from the party
  and the agent and each run's start and end. Read any brief supplied as
  system text with `task turn`.
- **A reply is not a result.** The agent's words answer the party,
  and the chat goes on: it ends only when its party closes it.

## How it changes

- **Running, then parked:** a run answers, waits a while for more
  words, then parks; the chat waits for news, `Waiting for news`, and
  a message makes it due for its next run.
- **Closing, then closed:** closing moves the live direct delegates
  the party names to the party, cancels the others at once, then
  gives the chat's run its template's grace, 5 seconds in the stock
  template, and cancels it. A closed chat is not reopened.

## What temper guarantees

- **Words between turns:** a message sent while a run works reaches
  it at the next turn's boundary.
- **Long chats continue:** when saved history cannot be resumed, the
  next run starts fresh with recent conversation text and pending
  messages. If that history cannot be read, a retry continues with the
  pending messages alone. An agent failing to start does not by itself
  mean the history is unusable: retries keep that history and your pending
  words. Repeated agent failures can still hold the chat as out of tries.
  The operator's run-failure log keeps the startup cause and diagnostic;
  release retries the task (temper help task).
- **Each delegate decided at the close:** none is left without an
  owner; the ones not moved are cancelled with the chat.
- **The transcript stays** after the close: `chat show` and `task
  show` with `--run` read it.

## Acting on it

- **In the client:** start a chat in its own copy, then ask for a draft
  or a change in your words. If it offers to start work in a way, accept
  the offer in the chat or in Needs you.
- **Read a run's brief:** `temper ctl DIR chat show TASK` prints the
  gathered brief, including charter document sections and their recorded
  commits. Follow `chat show TASK --before CURSOR` as printed to reach
  older transcript pages. `task text` reads a task's specification or
  instructions; those fields do not establish which document content a
  run received. For individual turns, `task activity TASK` gives the
  attempt and turn as `A.T`; `task turn TASK A.T` reads its parts, with
  `--part PART --from OFFSET` to follow a cut part's continuation.
- **Starting model:** `chat start --model` sets the model for every run.
  Without an explicit model, a new chat starts on the model its composer
  shows.
- **ctl:** `chat start` without `--template` starts a chat in its own
  copy of the project repository. If it offers to start work in a way,
  read the offer with `offer list --project PROJECT` and accept it with
  `task accept TASK OFFER --as-allowed --key KEY`. To start work without
  a chat, use `work start --way NAME`. `chat show` reads either kind of
  chat; `task message` sends it words; `chat close` ends it, and the same
  `chat close` again gets its first answer. `task show TASK --until
  replied` returns once it has answered or waits on someone; `task tree`
  shows the work started from the chat.
- **To describe how you work,** start Ask temper:

  ```
  temper ctl DIR chat start --project PROJECT --template ask-temper TEXT --key KEY < /dev/null
  ```

  On the web, choose **Ask temper** in the project's rail or **Ask** in
  the tab bar to open its newest open chat, or start a new one.
- **Ask temper** also starts with `--template 5`. It reads with `see`,
  keeps its chat's document with `document`,
  keeps a line about you across your chats with `remember` when you ask
  it to, and proposes settings with `propose_settings`. On the web, the
  lines it keeps are on **What temper remembers about you**, in your
  menu, where you change or delete them.

## Limits

For the configuration members that need a restart, read `temper help configuration`.

- `chat start --template` starts Ask temper alone, without a copy.
  Any other template is refused before sending a start (exit 1), naming
  the project's ways or pointing to `way list --project PROJECT` if they
  couldn't be read.
- temper does not promise a final summary before the close's grace
  ends.
- A chat started from a template whose request goes past what the party
  may start alone is proposed instead, and starts only once accepted.
