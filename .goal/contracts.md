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
    /// Each list left lacking one it was to gain, ascending by `Lacking`.
    pub left: Box<[Left]>,
}

/// A list a start could not bring every executor to.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Left {
    pub list: Lacking,
    /// The executors it lacks and was to gain, in `Defaults::brought`'s order.
    pub executors: Box<[authority::Executor]>,
    /// Why: its own bound (`authority.executors` for a setting's list,
    /// `tasks.executor_kinds` for a task's), or its setting's widened value
    /// failed its check and the setting was kept whole.
    pub why: LeftBy,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Lacking {
    /// A setting's ceiling: `Rules`, `Policy(n)` or `ProjectPolicy { project }`.
    Ceiling(Setting),
    /// One of a policy's roles, by number.
    Role { setting: Setting, role: u32 },
    /// A live task's delegation.
    Task(u64),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LeftBy {
    Bound,
    Check,
}

impl Core {
    /// What the last start brought; empty until a start has ended, and after one
    /// that brought and left nothing.
    #[must_use]
    pub fn settings_brought(&self) -> &settings::Brought;
}
```

- A list near its bound takes what fits, in `brought`'s order, and is named in `left` with the rest. Nothing is dropped to make room.
- A list is in `left` only where its own bound, or its setting's check, stopped it, never where what it fits under lacks the executor. For example, a delegate whose creator lacks job 6 is not named; its creator is.
- For `LeftBy::Check`, the entry is the setting's `Ceiling`, with every executor the setting was to gain across its ceiling and roles, deduplicated, in `brought`'s order. No `Role` entry is made for that setting.
- A project's policy can be in both `gained` and `left`: it gained in its ceiling and in some roles, and one role was left at its bound.
- `executors` holds the executors gained anywhere. An executor that only appears in what was left is not in it.
- `Lacking` orders by its arms in declaration order (every `Ceiling`, then every `Role`, then every `Task`), then by its setting as `Setting` orders, its role or its task number. If `Setting` has no `Ord`, order `left` the same way by hand and drop the derive.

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

## 4. What live work hands down

The narrowing's change makes this and switches every builder that composes a delegate from a live task's own authority to it (jig's `domain/authority.md`, 6, *Effective authority*).

```rust
// jig-domain-core, beside `Core::creating_offer`
impl Core {
    /// The task's delegation context as `tasks.delegation(task)` gives it,
    /// its `authority.delegation.kinds` keeping, in their order, only the
    /// executors the deployment's rules' ceiling and its project's policy's
    /// ceiling hold now; the rules' ceiling alone for a task in no project.
    /// Nothing else of the context changes; an empty list stays empty.
    #[must_use]
    pub fn handed_down(&self, task: u64) -> Option<tasks::DelegationContext>;
}
```

- `tasks.delegation` itself is unchanged: jig's fit checks read the stored authority, which still holds the executor, and a narrowed child fits under it.
- The agent's own `delegate` tool, a party's batch and an accepted proposal are not composed from a task's authority: they keep being checked as asked.

## 5. A ceiling's finding names its executor

The ceiling refusal's change makes this, as change 27634 made section 2.

- `jig_domain_contract::effects::Finding::Authority { source: Source, lacks: Lacks, executor: Option<ops::AuthorityExecutor> }`.
- `executor` is filled by `check.rs`' `ceilings` where `lacks.executors` is set: the first executor of the delegate's `authority.delegation.kinds`, in its order, that the ceiling lacks. It is `None` where `lacks.executors` is unset, and for a row stored before the field existed.
- Stored: `jig-store-core-v6`'s `FindingAuthority` gains it as an added field with a default (none), using the executor enum section 2 added.
- Words: the tool's `missing executor permission for charter 19 (rules.ceiling.delegation.kinds)`, through `executor.words()` as `Finding::Executor`'s are; a hold's, the per-source words of temper's `domain/forge/change/repairs-releases.md`, 1, through `hold_words::executor`.
