# people: status

2026-11-30. Where jig's code lags or departs from [README.md](README.md).

- **Not yet:** 5, *words*: no inbox shows words for a person, neither a person task's nor those passed up to them, and no `Seen` takes them [in flight: change 27371].
- **Not yet:** 5, *questions*: a question passed up to a person from a task that reads none reaches them only from a gathering they requested, and only with the person's answer on [in flight: change 27366].

- **Not yet:** 5, *Bounded*: needs are read from the child's cached prefix of `people.inbox_entries`, and past it a page goes to the store, which holds none, so the later pages of a party's needs are empty [in flight: change 7577].
- **Not yet:** 10: the world's story of an owner's deletion refused while a task is live [in flight: change 628].
- **Not yet:** 10: the world's stories of a deleted project's read answered gone and an owner's deletion answered removed after it ended [in flight: change 629].

Section 4's `Domain::sole_owner` is present: it reads the deployment's
roster without allocation or mutation, including during restore, and
answers none with no owner, several owners or an unreadable roster.
The project-members table covers those cases.

Unlisted sections, including public reading (13) and `acts.md`, 1's refusal of a
live task's move to its current requester as not offered, have no known gap.
Loading goals ended before publication or across a restart remains
deferred in section 11; a connector's retained commits do not widen the
tasks handed from the public index (`public-reading.md`, 3, 9).
`public-reading.md`, section 3's title decision is carried by temper's publication help and
completed ctl answer. No acknowledgement precedes `SetVisibility`; that
client step remains deferred in temper's `client/ctl/README.md`, section 11.

- **Departs:** 5, 7: the person's own answer is off by default, behind
  `Core::person_answers()` (`jig-domain-core/src/inbox.rs`), because
  each application opts in before the first step, as temper does. With
  it off, the asked task answers and relays. With it on, the inbox holds
  unanswered questions to a person's conversations alone, for that person
  to answer; a question to any other task its person asked for is the
  task's to answer. Credits stored
  before it was set, naming a task answerer, route by the question's
  current inbox owner, and moving a recipient re-points its incoming
  person-answerer credits to its new person.

Section 3's browser-approved sign-in uses the clients' component's
`Whose` and an ordinary sign-in with no held credential. Nothing reaches
people before the take; the joint-client stories cover the approving
party and an approval never taken making no sign-in.
- **Not yet:** 3: a service removed. 
  the unbuilt party acts remain `acts.status.md`, 1. 5: retention; a
  delegate's question to a conversation kept with the conversation. 6:
  a chat answering its delegates' questions and asking its person by a
  person task.  orphan note entries remain `acts.status.md`, 2.
