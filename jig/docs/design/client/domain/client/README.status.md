# client: status

2026-12-03. Where jig's code lags or departs from [README.md](README.md).

- **Not yet:** 11, the receiving rule: a current call's input, a written call's input and a decoded call's members keep their ceilings, and the link converts them at their members' bounds [in flight: change 31479]
- **Not yet:** 11, the receiving rule: a task's text piece keeps its ceiling [in flight: change 31481]
- **Not yet:** 11, the receiving rule and `rows`: a circle's and a full refusal's tasks keep their ceilings [in flight: change 31483]
- **Not yet:** 11, the receiving rule: contracts' and results' names, states, values and fields, and an approval part's path segment, keep their ceilings [in flight: change 31489]
- **Not yet:** 11, the receiving rule: a proposed goal's parameters and a rejected proposal's reason keep their ceilings, and a proposed goal's words convert at their member's bound [in flight: change 31491]
- **Not yet:** 11, the receiving rule and an authority's entries: a pattern's segments, a held resource's path segment and a placed hold's reason keep their ceilings [in flight: change 31493]
- **Not yet:** 11, the receiving rule: configured model names, a catalogue's shown names and a policy's lists past `rows` keep their ceilings [in flight: change 31495]
- **Not yet:** 11, `DomainLimits.long_text`: a run's text, a document's text, a goal's words and an activity line's words leave the `long_text` class [in flight: change 31497]
- **Not yet:** 11, the receiving rule: members of variants no engine makes keep their ceilings, and the application's check of every narrowing [in flight: change 31502]



Unlisted sections have no known gap, including `watches.md`, 2's `watches_full`
fact for application watches through retries and recovery.

`watches.md`, section 2's `LinkView.expires` has no known gap: link and service
sign-ins and approval takes retain the answer's wall expiry, a held
credential starts with none, and dropping the sign-in clears it.
Keeping that expiry across an application's restart remains the
application's responsibility.

`conversations.md` and `README.md`, section 11 have no known gap in decoding a turn read alone:
`Read::Turn` uses the archive's byte bound, twice that bound for text
and smith's block ceiling and message ceiling plus one system message.
Opening turns include their supplied system text; version-6 archival reads
keep its absence. A call input past `turn_text`
is retained whole and unmarked, so tools can page through its last byte.
Turns carried by an activity page still use `turn_text`; a turn past
the archive's byte bound remains `README.md`, section 15's deferred read case.

`conversations.md`'s decoded model and effort, their window weight, `latest_llm`
and `caught_up` are present. The decoder keeps the names outside the text
budget; the thread's table covers unread activity, older pages and passing
over undecodable or nameless turns. `README.md`, section 15 defers latest-run metadata
independent of readable turns.

- **Departs:** 13: a turn answer that `translate::turn::inspect` cannot decode
  ends malformed before the link emits `Fact::UndecodableDocument`
  (`jig-client-protocol-link/src/component.rs`, `read_answer`). Other read
  answers that cannot decode emit the fact. The turn's early return remains
  separate from that shared decode arm; no reason for omitting the fact is
  recorded. Seen by reading.

- **Not yet:** 14, 16: the one-shot mode and its story, and a service in a host or world
  (the client takes `With::Service`).

