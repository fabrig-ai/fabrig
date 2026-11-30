# Contracts: new delegations reach live work and edited rules

These are the shapes this goal's changes share. They bind while the goal runs (`temper/docs/design/draft/design-economy.md`, 4.3). The lasting rules are in jig's `domain/engine/settings-store.md`, 1 and `domain/authority-checks.md`, 1.1, and in temper's `domain/forge/change/repairs-releases.md`, 1 and `protocol/configuration/stock.md`, 2.

## 1. What a start brought

This shape is made by the start's change. temper's change, the one that writes the start's line, reads it.

```rust
// jig_domain_core::settings (jig-domain-core-vocabulary/src/settings.rs, beside Defaults)
/// What a start brought of `Defaults::brought`, and where it could not
/// (jig/docs/design/domain/engine/settings-store.md, 1).
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Brought {
    /// Executors some holder gained, in `Defaults::brought`'s order.
    pub executors: Box<[authority::Executor]>,
    /// Settings that gained one: `Rules`, `Policy(n)`, `ProjectPolicy { project }`,
    /// ascending as `Setting` orders.
    pub gained: Box<[Setting]>,
    /// Live tasks that gained one.
    pub tasks: u32,
    /// Settings that lack one they were to gain and were left, at a list's bound
    /// or because the widened value failed its check; ascending.
    pub left: Box<[Setting]>,
    /// Live tasks that lack one they were to gain, left at `tasks.executor_kinds`.
    pub tasks_left: u32,
}

impl Core {
    /// What the last start brought; empty until a start has ended, and after one
    /// that brought and left nothing.
    #[must_use]
    pub fn settings_brought(&self) -> &settings::Brought;
}
```

- A project's policy can be in both `gained` and `left`: it gained in its ceiling and in some roles, and one role was left at its bound.
- `executors` holds the executors gained anywhere. An executor that only appears in what was left is not in it.

## 2. The finding names its executor

This change is the refusal's.

- `jig_domain_contract::effects::Finding::Executor { source: Source, executor: Option<ops::AuthorityExecutor> }`.
- `executor` is the executor the check found missing: the batch member's executor or, where the batch's closer is what is missing, the closer's procedure.
- The check always fills it. `None` comes only from a row stored before the field existed.
- Stored: `jig-store-core-v6`'s `FindingExecutor` gains the executor as an added field with a default (none), and the schema gains the executor enum it needs, after the tasks family's `AuthorityExecutor` (`skein/docs/design/data/codec/README.md`, 3).

## 3. An executor in words

The refusal's change makes this function. The change that writes the start's line reads it.

```rust
// temper-engine-domain-forge-vocabulary/src/hold_words.rs
/// `charter N`, `procedure N`, `role N` or `job N`
/// (temper/docs/design/domain/forge/change/repairs-releases.md, 1).
pub fn executor(words: &mut List<u8>, executor: jig_domain_authority::Executor);
```

The crate already names `jig_domain_authority` (`hold_words.rs` imports it as `authority`). The finding carries the contract's `ops::AuthorityExecutor`, which the caller converts with the existing translation (`jig-domain-core-vocabulary/src/translate.rs`) or by matching its four arms.
