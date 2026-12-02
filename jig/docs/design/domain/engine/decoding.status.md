# decoding: status

2026-12-02. Where the tree's code lags or departs from [decoding.md](decoding.md).

- **Not yet:** 5: *An answer it can't read says why*: the engine's own invalid ends (parts past their bounds, an `Ended` answer with no end, saved state, a message never offered, the batch's bytes) are a bare `End::Failed(Invalid)` [in flight: change 30400].
- **Not yet:** 5: *An answer it can't read says why*: temper's result codec drops its decode or translation error [in flight: change 30399].

- **Design departs:** 3: a staged call is taken up and forgotten through its connector's `requests` capability, and kept by the root for its connector, where `temper/docs/design/draft/jig-domain-api.md`, 8 gives its typed request to the connector and forgets it by an `effects` notification (6.3). Why: a staged call is no effect until its connector describes it, an application's own requests are decided through `requests` (the draft's 5.3), whose `Drop` already forgets a prepared request, and a connector that keeps the part itself waits for its calls to be operations (10). Decided by the goal's designer, 2026-11-29.
- **Design departs:** 3: temper stages the calls to jig's tools whose translation reads its root's state, and its root gives the engine the run's act or read; and the core's `Event::NamedAnswer`, an application's decision of its own tool, stays an input a root makes, where the draft's 8 lists `NamedAnswer` among what goes. Why: the protocol layer reads only what arrives with a record (1), and an application's own tool is decided by its connector until a connector's calls are its own capability's (10). Decided by the goal's designers, 2026-11-29.
