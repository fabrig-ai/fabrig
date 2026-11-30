# A goal's provenance

Where a goal came from, as its words say it: the draft it builds and the chat it was started from, in the lines `Draft: ` and `Chat: ` that code writes ahead of a goal's words, and the one reading that the goal's page, its closer and late-red filing share. Who writes them is the client's Start goal (`../client/pages/goal.md`, 3, and a chat's start, `../client/pages/chat/document.md`, 1); what each reader does with them is its own document's. From [../draft/any-project.md](../draft/any-project.md), 6.1.

## 1. The lines

- **`Draft: PATH`:** the repository path of the draft the goal builds, as Start goal was given it: typed in its Draft field, a landed draft's row, or a chat's slug under the root's `docs/design/draft/`. **`Chat: TN`:** the chat whose document the goal was started from, N its task number in decimal.
- **Ahead of the words:** the goal's name is its first line, as jig takes a task's title. The lines follow it at once, `Draft:` then `Chat:`, each where the start has one; then a blank line and the goal's words: the request, a draft's "Build PATH.", a chat's snapshot. `Asks: always` stays the last line, where it is chosen (`../client/pages/goal.md`, 3). A goal with neither line, a request alone, is its name, a blank line and its words.
- **Written by code alone:** Start goal writes them from what it was given, never from what a person or an agent typed (section 3). A goal started any other way (`temper ctl`, an agent's `goal` tool, a milestone's goals) carries what its starter wrote, read by the same rule.

## 2. One reading

- **The first of each:** a goal's draft is the first line of its words that starts with `Draft: `, its path the rest of that line with trailing ASCII whitespace, a `\r` included, dropped; a first line whose path is then empty names no draft. Its chat is the first line that starts with `Chat: T`, where that line's rest, trailing ASCII whitespace dropped, is a decimal that fits a `u64` with no leading zero; where the first is anything else, the goal names no chat, whatever a later line says. A line counts only from its start: a phrase inside a line never does.
- **One function each:** `temper-client-protocol-wire`'s `goal_draft(words: &[u8]) -> Option<&[u8]>` and `goal_chat(words: &[u8]) -> Option<u64>`, pure, beside the goal's words constants (`agent/tools-goal.md`, 1), the lowest vocabulary the client and the engine both name. Every reader takes them, and none reads the lines another way:
  - the goal's page, through `goal::draft_of` (`../client/pages/goal.md`, 2);
  - its closer's landing words (`forge/branches-closer.md`, 1, *Land*);
  - late-red filing, which keeps the path on the change's row within 256 bytes (`red-findings.md`, 3).
- **Why the first, not the last:** code's lines come before any words a person or an agent wrote, so wherever code wrote a line, the first of its kind is code's: a chat's document holding a `Draft:` line, or a request quoting one, can't move a goal's draft or its chat. Read last, a line in a request or a document, which follow code's, would win.

## 3. A line the person typed

- **Refused at Start:** Start goal refuses to send words in which a line the person typed would read as one of these: a line of the request that starts with `Draft: ` or `Chat: `, or a Name or a Draft holding a line break. The sheet stays open and says why (`../client/pages/goal.md`, 3, *Its ends*).
- **Why:** where Start goal writes no `Draft:` line, a request alone, or no `Chat:` line, a draft without a chat, the request's own line would be the first of its kind; and a Name's or a Draft's second line would come before code's. A chat's snapshot needs no check: code writes both its lines ahead of the document, so nothing in it is first.

## 4. Older goals

- **Read as they were:** a goal started before code wrote the lines ahead has them after its words: "Build PATH.", then `Draft: PATH` and `Chat: TN`; a chat's, after its snapshot. Read by section 2's rule, its first line of each is its draft and its chat, so its page, its landing and a late red name what its closer and its filing named before; the page agrees with them, where it read the last.
- **No stored form moves:** the lines are a task's words, kept as written, and no wire or store family changes. A client of the build before reads the new words as any words.

## 5. Later

- **A chat's draft with no path** ([../draft/any-project.md](../draft/any-project.md), 6.1): a chat's snapshot as the goal's words with no `Draft:` line, its draft committed where the project's convention says, comes with one door's documents ([../draft/one-door.execution.md](../draft/one-door.execution.md), section 2). Until then a chat's goal keeps its `Draft:` line naming its slug under the root's `docs/design/draft/`.
