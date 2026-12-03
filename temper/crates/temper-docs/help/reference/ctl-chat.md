# temper ctl chat

Kind: reference

Chats: start, read, attend or close one.

## chat show

```
chat show TASK [--before CURSOR]
  TASK (task): a number; required. The chat's task number
  --before CURSOR: a cursor, as a read prints it; optional. The cursor a page printed, to read further back
Read a chat's conversation from its end
Prints: The conversation, oldest line first: each turn's conversation words, each run's start and end, then `read on with: chat show TASK --before CURSOR` or `no more`
--json: the record chat.
Key: none.
Each page is older than the one before it. A run still writing
adds its words so far. Read the brief supplied to the run and its system text with task turn TASK A.T,
including charter document sections and their recorded commits.
Read task activity TASK to find its attempt and turn as A.T, then
task turn TASK A.T for its parts and printed continuations.
Tool inputs, outcomes and result summaries are read with task turn TASK TURN;
they consume no conversation words budget. JSON leaves those payload fields null.
```

## chat start

```
chat start --project PROJECT [--template TEMPLATE] TEXT [--model MODEL] [--effort EFFORT] [--sub-agent MODEL[:EFFORT]]... [--speed SPEED] [--sub-agent-speed MODEL:SPEED]... [--budget AMOUNT] [--as-allowed] [--deadline TIME] [--no-deadline] [--priority PRIORITY] [--ci yes|no] [--up-to-date yes|no] [--approval ROLE:PEOPLE|none]... --key KEY
  --project PROJECT: a project's name or number; required. The project
  --template TEMPLATE: a name or number from 0 to 18446744073709551615; optional. Ask temper only: --template ask-temper or --template 5 starts it without a copy
  TEXT (text): text, at most 1048576 bytes, or - to read stdin; required. The opening words
  --model MODEL: text, at most 1048576 bytes, or - to read stdin; optional. A model the chat may use, as model list shows it
  --effort EFFORT: text, at most 1048576 bytes, or - to read stdin; optional. An effort that model offers
  --sub-agent MODEL[:EFFORT]: text, at most 1048576 bytes, or - to read stdin; repeated, at most 64. Sub-agent choices: each model once, its effort optional as --model's
  --speed SPEED: text, at most 1048576 bytes, or - to read stdin; optional. The main model's speed; needs --model
  --sub-agent-speed MODEL:SPEED: text, at most 1048576 bytes, or - to read stdin; repeated, at most 64. A sub-agent's speed; repeatable, each model once
  --budget AMOUNT: an amount with at most two decimals, as 130 or 1.25; optional. The work's spend, as task show prints it; or --as-allowed
  --as-allowed: a switch. Take all your role allows instead of a named budget
  --deadline TIME: text, at most 1048576 bytes; optional. UTC to the minute, as 2026-10-24T17:00Z
  --no-deadline: a switch. Give the work no deadline; the alternative to --deadline
  --priority PRIORITY: a number from 0 to 4294967295; optional. Override the work's priority
  --ci yes|no: one of yes or no; optional. Require passing CI for the work's landings
  --up-to-date yes|no: one of yes or no; optional. Require the landing to be up to date
  --approval ROLE:PEOPLE|none: text, at most 1048576 bytes; repeated, at most 4. An approval by owner or a numbered role; repeat for different roles, or give none alone
Start a chat with a copy, or Ask temper without one
Prints: `done: task N, chat`, then the source and save notice for a chat with a copy; with a template, `proposed: PROPOSAL, to RECIPIENT` when another party must agree
--json: the record chat_create.
Key: --key KEY, required.
--effort needs --model; omitted, it takes the model's default effort.
--model wins every run; otherwise keep the recipe or template choice.
--sub-agent replaces first sub-agents; it needs --template and --model.
Two distinct models from model list:
--sub-agent MODEL_A:EFFORT_A --sub-agent MODEL_B:EFFORT_B
Available choices only: they neither start children nor assign by order.
The parent's sub_agent selects optional llm; omitted, main's model/effort.
Each model has one child effort; multiple children may use that choice.
--speed needs --model; --sub-agent-speed needs a model from --sub-agent.
Choose a speed from model list, or standard. Faster costs more.
Omitted: the charter's speed or the model's default.
Flag refusal names flag, value, bound; nothing made.
Template starts past bounds can be proposed (exit 0). Otherwise:
`chat not offered` or `chat exceeds offered bounds` (exit 1).
Without --template, the chat has its own copy of the project repository.
An unoffered --template fails (exit 1), naming offered chat templates.
Other templates are refused (exit 1) before sending a start. The refusal
names the project's ways: omit --template for a chat, or use work start --way NAME.
Then task show TASK --until replied.
```

## chat close

```
chat close TASK [--move TASK]... [--reason TEXT] --key KEY
  TASK (task): a number; required. The chat's task number
  --move TASK: a number; repeated, at most 8. A live delegate to move to your party
  --reason TEXT: text, at most 1048576 bytes, or - to read stdin; optional. Why; empty when absent
Close a chat: move the delegates you name to your party, cancel the rest
Prints: `done: task N, close`
--json: the record close.
Key: --key KEY, required.
Every live delegate that `--move` does not name is cancelled with
the chat. A `--move` naming no live delegate fails, `move is not a
live delegate` (exit 1).
```

## chat attend

```
chat attend CHAT [--leave]
  CHAT (chat): a number; required. Your chat holding a copy
  --leave: a switch. Forget the lease instead of renewing it
Attend your chat for 90 seconds, or leave it
Prints: `attended: chat N` or `left: chat N`; unknown chat exits 2
--json: the record chat-attendance.
Key: none.
Sends one request; it does not keep renewing the lease.
```
