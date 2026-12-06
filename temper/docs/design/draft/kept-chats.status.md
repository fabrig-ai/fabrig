# kept-chats: status

2026-12-06. Where the design lags or departs from [kept-chats.md](kept-chats.md).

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
