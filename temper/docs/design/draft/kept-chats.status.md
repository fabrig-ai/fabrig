# kept-chats: status

2026-12-06. Where the design lags or departs from [kept-chats.md](kept-chats.md).

- **Design departs:** 2, *A row does not say a turn was committed*: a
  task's `last_activity` does move on a committed turn, set as jig
  admits the turn, as well as on words, news and a delegate's end; the
  design says so (`../client/tui/pages/kept-chats.md`, 2, *Which*) and
  keeps the read ahead keyed on a row's state, as the user chose, since
  the time moves at each turn of a working chat. The goal's designer's
  finding, 2026-12-06.
- **Design departs:** 4: the row's state that the read ahead compares is
  the kind of its chat status, with the kinds of work counted as one,
  not the row's words (`../client/tui/pages/kept-chats.md`, 2, *A row's
  state*). Two reasons: the words are the view's, which the root that
  reads ahead cannot read, and they change with each tool a working chat
  uses, which would read the chat again at each call. A chat whose run
  ended or whose wait began is still read. The goal's designer's choice,
  2026-12-06.
- **Design departs:** 4: a read ahead waits until the client has no read
  out at all, not only until the launchpad's and the page's are in
  (`../client/tui/pages/kept-chats.md`, 2, *How*). jig's client counts
  its reads out, and the session's few reads answer within a round
  trip, so the rule is simpler and still never delays a read the person
  waits on. The goal's designer's choice, 2026-12-06.
- **Design departs:** 3, *Said while it catches up*: once caught up,
  the blank row stands alone at once only where the conversation is
  shorter than the body. Where it fills the body, the row's place stays
  empty under the blank row until the conversation next gains a line or
  the body is laid out anew (`../client/tui/pages/working-row.md`, 1,
  *While a kept chat catches up*). Dropping the row there brings a line
  in at the top and moves every row down by one, so the two lines of
  that item can't both hold. The empty row keeps the one the item gives
  as its reason, that the conversation does not move. The goal's
  coordinator's choice, 2026-12-06.
