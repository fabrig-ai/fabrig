# model-catalogue: status

2026-12-14. Where the design lags or departs from [model-catalogue.md](model-catalogue.md).

Sections 4 and 6's store step is carried by jig's model settings and
catalogue, smith's endpoint limits and charter model names, temper's binary
stock, Ask temper's `see` and `propose_settings`, Settings, Models and the help. The Models
page account is `415e659c54`; its render comparison remains temper/ui's
after-landing work (`../client/README.md`, section 5). Section 5's worker
reads, retained per-account lists, catalogue updates, offer narrowing and
Settings read states are carried by the design and code. The design lags,
departures and open decisions below keep this draft.

- **Design lags:**
  - 3: `../client/pages/README.md`: an unusable account has a fix only
    while its provider has no offered model, so it has no separate line beside
    a usable account of the same provider. `../client/README.md`, section 5 defers those separate
    account rows. Settings, Models is
    `../client/pages/README.md`, *The `Models` tab*.
- **Design departs:**
  - 5, *Who reads*: smith's `protocol/agent.md`, 6.1: the agent makes the one request in a process of its own, `--list`, where smith's host half runs it as it runs a program's status, and no run channel carries it, since a run's channel, domain and lifecycle hold nothing a read needs. The worker's channel carries the request and answer (jig's `protocol/channel/records.md`, 1 and 2): decided by the cut of `model-catalogue-3`, 2026-11-07.
  - 5: skein's `llm/wire.md`, 1.9 reads one page, at most 256 rows by default,
    rather than every page of a provider's list. The cut of
    `model-catalogue-3`, 2026-11-07 chose one bounded request; later pages
    remain jig's `domain/engine/README.md`, section 10's deferred work.
  - 3, against 5's *A read that fails keeps what the store has*: jig's `domain/accounts-lists.md`, 1: an account whose read fails after a good one keeps that good read's names, where 3 has its read failing take the stock, so that a provider's bad hour moves no picker. An account with no good read takes the stock, as 3 says: decided by the cut of `model-catalogue-3`, 2026-11-07.
  - 3: jig's `domain/accounts-lists.md`, 1: a person's added name is offered whatever a list says, where 3's "its last read holds the name" would hide it, since 6 is the way to what a provider doesn't list: decided by the cut of `model-catalogue-3`, 2026-11-07.
  - 5, *The table*: jig's `domain/accounts-lists.md`, 1: an account's first source says whether it has a list, so an Anthropic account with Claude Code first and a key after reads nothing, since the order decides who pays and a key's list doesn't say what that subscription serves: decided by the cut of `model-catalogue-3`, 2026-11-07.
  - 5: jig's `domain/engine/settings-catalogue.md`, 2: a list's window and output come no larger than the stock's, and a name's figures are its first read's, since 2 has them stay the stock's whatever a provider allows and a read must not undo what an accepted proposal set: decided by the cut of `model-catalogue-3`, 2026-11-07.
  - 4: jig's `domain/engine/settings-catalogue.md`, 1: a person's removal of a list's model makes it a person's, so that a list naming it again doesn't bring it back: decided by the cut of `model-catalogue-3`, 2026-11-07.
  - 3: `../client/pages/README.md`, *Ask temper's page*: there is no "Models by role" starter to name connected accounts, since Ask temper's opening shows the stock ways to pick in place of its starters: the look request `ask-temper-ways`, the user, 2026-11-08.
  - 3: `../domain/agent/agents.md`, 1 gives the inventory the offer alone, but
    serves a charter's full value when read, including unoffered models, and
    proposal validation accepts configured models outside the offer: the
    `model-catalogue-1` cut chose this because proposals need whole charter
    values. Ask temper's instructions (`ask-temper.md`, section 8) say
    nothing of models outside the offer, where 3 has the configuring agent
    neither propose nor mention them, as `ask-temper.md`, section 9 drops
    the configuring agent and its instructions (the user, 2026-11-07).
  - 3: `resolved_default` is each template's, not one a project's (jig's `client/domain/contract/documents.md`, 1), since Ask temper's charter's order differs from a chat's, so that Ask temper and a new chat can each say their own: decided by the cut of `model-catalogue-1`, 2026-11-06.
  - 4: a model's removal withdraws it and keeps its setting, as an exception to jig's `domain/engine/settings.md`, 1's general removal rule, specified in its 17.11, so that a number is never given to another name and a task keeps its model: decided by the cut of `model-catalogue-2`, 2026-11-06.
  - 6: "Add a model by name" and the picker's switch are `ChangeModel`, a request of their own that the core makes into one change at the newest revision, where the draft has them as any setting's change, since a client holds no model whole and a switch can't go stale: decided by the cut of `model-catalogue-2`, 2026-11-06.
  - 4: a provider names an `endpoint` for its added models and an endpoint declares its `limits`, which the draft leaves implied: decided by the cut of `model-catalogue-2`, 2026-11-06.
  - 3: this draft and `../client/pages/README.md` don't say what a started chat's change across LLM providers, or to a window too small for its conversation, does. What smith and jig already do stands, as the plain thing: decided by the cut of `ui-model-next-turn`, 2026-11-06, which changes none of it. Across LLM providers or accounts the run's check chooses an account again (jig's `domain/tasks/changes.md`), and the window is carried over, compacted on the new model without the provider's opaque replay (smith's `domain/session-context.md`, 1.2). On the same account, a smaller window is reached through a compaction on the old model. A conversation too large for the new model fails as a compaction's *context too long* does (smith's `protocol/transcript.md`, section 11): the chat is held, "the run no longer fits the model's window of N tokens" (jig's `client/domain/contract/documents.md`, 5), its transcript kept and nothing cut, and its person can choose another model, since a held task can still be amended (jig's `domain/tasks/changes.md`).
  - 3: `../protocol/configuration/stock.md`, 8: both rows' OpenAI first choice is `gpt-6.2-sol`, where this draft's table names Sol 6.1, so that a fresh box on a ChatGPT plan alone takes GPT-6.2 Sol; Sol 6.1 is one of the rest: draft-11's request of 2026-12-02, after the user found that day that such a box took GPT-6.1 Sol.
  - 3: `../protocol/configuration/stock.md`, 8: implementers and reviewers take `gpt-6.2-sol`, then `claude-sonnet-5-5`, and the goal's agent Opus 5.5 and GPT-6.2 Astra at `xhigh`, where this draft's table puts Opus 5.5 first at its default effort for every stock charter; chats keep Opus 5.5 first as models of their own, no longer the implementer's: the user, 2026-12-14.
  - 1, 3, 4 and 5: `../protocol/configuration/stock.md` and `../domain/agent/agents.md`, 1 say Ask temper, charter 11 and template 5, where this draft says the configuring chat, the configuring agent and Configure temper; 3's row of the configuring agent's models is charter 11's: `ask-temper.md`, section 9, the user, 2026-11-07 ("just drop the old one").
- **Open:**
  - 4: a deployment with no stock provider, such as a local model's alone, has no default model, and its start is refused at `engine.llm.providers`; how its first model comes in is undecided.
  - 8: Haiku 5.5; a plan that lacks a model; a role's models on a page.
