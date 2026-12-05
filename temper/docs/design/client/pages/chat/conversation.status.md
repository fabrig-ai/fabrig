# conversation: status

2026-12-05. Where the tree's code lags or departs from [conversation.md](conversation.md).




- **Not yet:** 1, *while it runs*, on an agent's task's page
  (`../task.md`, 2): its call under way comes from the run's `call` alone, since
  `Task` (`temper/crates/temper-client-domain-pages/src/pages/task.rs`) drops
  the call jig streams on the run's text, so an agent's first call shows only
  once its turn commits. A chat's page takes it from either.

- **Not yet:** 2: the long-message and composer manual proof remains `../../view.status.md`, 4.

- **Not yet:** 2: the whole-bound manual reading check remains `../../web/testing.status.md`, 3; the failed-head retry remains `skein/docs/design/ui/web/README.status.md`, 7.

Section 2's *Opening history* has no known implementation gap in the
domain: `Chat::accept_activity` (`pages/chat.rs`) reads on from a chat's
first page only while its held lines weigh under `OPENING_WEIGHT`, 2,880
bytes, and the domain's `a_chat_opens_to_its_opening_or_a_screen_and_a_half`
holds a short chat reaching its opening, a page one byte under the weight
reading on, and one at it stopping with its older cursor, which `Older`
then reads. The browser's story 14 (`../../web/testing.md`, 6) checks it after
landing; its later failures are `../../web/testing.status.md`'s, 3 and 6.

- **Departs:** 2, *While a read is out*: the failed-head retry gap remains `skein/docs/design/ui/web/README.status.md`, 7.

- **Not yet:** 3, *Drawn* and *The ways rail*: a `way` view draws nothing in a reply or the chat's document. [in flight: change 35571]

- **Not yet:** 3, *Read when shown*: a `way NAME tN` naming the page's own chat is read again only when the `settings` watch names a newer revision, not when its copy's head moves. [in flight: change 35572]
