# Ways' models: the goal's contracts

Provisional, 2026-11-29. The shapes the changes of goal W6
(`../../draft/ways.execution.md`, W6) share and no other area reads,
binding as any delivered design section (`../../draft/design-economy.md`,
4.3). No lasting document cites this one; the goal's last change deletes
it. Names are Rust paths; `Option` is a member left out; `Name` is the
reader's `Box<[u8]>` holding a name (`../../protocol/temper-dir.md`, 4).

## 1. The reader: `temper-protocol-ways`

Re-exported by `temper-protocol-temper-dir` as the reader's other types
are. The forms are `../../protocol/way-file.md`, 3.1 and 7.1.

- `WayLlm { model: Option<Box<[u8]>>, effort: Option<Box<[u8]>>, speed:
  Option<Box<[u8]>>, sub_agents: Box<[WayModel]>, later:
  Option<Box<WayLlm>> }`: an agent's models by the catalogue's names,
  each as written. `sub_agents` is empty where it is left out or `[]`;
  a `later`'s own `later` is always `None`.
- `WayModel { model: Box<[u8]>, effort: Option<Box<[u8]>>, speed:
  Option<Box<[u8]>> }`: a sub-agent's.
- `Executor::Agent { charter: AgentCharter, settings: Option<Name>, llm:
  Option<WayLlm> }`: `llm` is `None` where the executor names none of
  `model`, `effort`, `speed`, `sub_agents` and `later`.
- `write_llm(value: &WayLlm) -> Box<[u8]>` and `read_llm(text: &[u8])`,
  returning `Result<WayLlm, _>` with `read_change`'s error type: a
  recipe's models text, `read_llm(&write_llm(v))` giving `Ok(v)`.
- `WayChange.producer_llm: Option<WayLlm>` and the change text's
  `WayGate.llm: Option<WayLlm>`: the producer's and each gate's recipe's
  `llm`, its `later` `None`, written and read by `write_change` and
  `read_change`.

## 2. The choice at a creation: `temper-engine-domain-ways`

- `work::models::recipe_choice(tasks: &jig_domain_tasks::Domain,
  catalogue: &[jig_domain_core_vocabulary::Model], charter:
  &jig_domain_core_vocabulary::Charter, models: jig_domain_tasks::Models,
  named: &WayLlm) -> (Option<jig_domain_tasks::LlmChoice>,
  Box<[Box<[u8]>]>)`, `Model` and `Charter` as `work::models` names them
  today: `named` taken against the catalogue, the settings charter
  `charter` at the newest settings and the authority's `models`, as
  `../../domain/ways/README.md`, 3 says. It answers the kept choice in
  jig's form, with no account, `None` where nothing is kept; and each
  part dropped, in the order main, each sub-agent, `later`, worded as a
  PART of `../../client/ctl/ways.md`, 2. With `Models::All` it checks no
  authority, as the `Ways` read does. A choice it keeps passes
  `tasks.check_llm(charter.number, models, …)`.
