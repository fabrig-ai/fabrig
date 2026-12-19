# skein's fakes: unbuilt

What the fakes' old documents asked for that the code does not build, one item a line, with the document it came from.

- A drawn agent's capture in a printed form, so a fresh-seed campaign's finding is pinned as a scenario without writing it by hand (drawn-agent.md).
- A drawn agent's capture read and replayed through the LLM's byte peer, for the worlds that play the fake over the wire; only the domain captures (drawn-agent.md).
- Shrinking a captured agent before it is pinned (drawn-agent.md).
- Laying more of a repository from facts: a closed issue or pull request not merged, labels, reviews, a dispatched run, a check waiting for a runner, and a rerun; a laying now has none of them (forge-laid.md).
- The peers' world handing a forge domain's image alone, laid as the peer's owner seeds it, to a freshly seeded forge peer whose protocol layer makes its own accounts, and checking its reads the same; the peer restores only a whole image, the domain's and the layer's together (forge-laid.md and forge-laid.status.md).
- Reads of a repository by its path as Forgejo answers them: a public repository shown to any token and a private one answered `404`, where the fake answers `403` to a caller with no grant who is no site admin, so no story finds a public repository the service's forge user may only read (forgejo.status.md).
- The GitHub layer refusing a push as GitHub's `GH013`, with its text, so the required-signatures fact is checked on the fake; a push reaches the domain, whose `Rejected` is its only refusal (github.md and github.status.md).
- The GitHub fixture's App, accounts and repositories built once, in the fake, for temper too: four of temper's builders each start `Peer::github` from their own `Config` (github.md and github.status.md).
- Question: the fakes share their neighbours' types, against the foundation's rule that a fake's vocabulary is its own: the Forgejo layer uses `skein-forge`'s request types and documents, the shared HTTP core `skein_forge::limits::Limits`, the LLM protocol `skein-llm`'s document types and codecs, the OAuth fake `skein-oauth`'s, the channel fake `skein-channel`'s frames, and the browser world's fake CDP peer `skein-browser`'s decoder; the recommendation was to amend the foundation's testing strategy (forgejo.status.md and llm.status.md).
- Question: the Forgejo layer's `Server` keeps a copy of each decoded request in an uncapped queue for `take_request`, which only the setup world drains, against the rule that an uncapped queue holds nothing a peer can push in; no reason is recorded (forgejo.status.md).
- Question: the shared HTTP core's `Connection` keeps the captured head, the reply in hand and its offset beside a data-less state, against the programming model's rule that a state holds exactly its data; no debt item names it (github.status.md).
