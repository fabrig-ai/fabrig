//! The people child's values at the engine boundary (jig/docs/design/domain/engine/README.md, 3).

pub use jig_domain_people::{
    ADDRESS, Accepter, AccountChange, AccountHolder, AccountHostFailure, AccountHostWhy, AccountMoveWhy, AccountWhy,
    ActGrant, ActKey, ActKind, AddressChange, Adoption, Again, Amendment, ApplicationScope, Authority, Bound, Budget,
    CapacityAction, CapacityCause, CapacityRefusal, CeilingDimension, CeilingHolder, Closer, Contract, DEPLOYMENT,
    Deadline, Delegation, DeletionStep, Dependency, DependencyStatus, DeploymentIntent, EndedBy, Ending, Entry,
    EntryKind, EscalationChoice, EscalationDecision, Exceeded, Executor, FailureClass, FieldRule, Flags, FullTable,
    Given, Grant, Guard, HoldOwner, HoldReason, Holding, Identity, IdentityKey, InitialOwner, Judge, Key, Kind, Lack,
    Last, LimitKind, Limits, LlmChoice, LlmLater, LlmWhy, LoginExit, MODELS, Malformed, Member, ModelEffort, Models,
    Moved, NAME_BYTES, NAMED_TASKS, NUMBERS, NameRule, Needs, NoteChange, NoteScope, Outcome, Parameter, Party,
    PartyIntent, Pattern, PermissionRole, PersonAddress, PersonResult, PolicyChange, PolicyRole, PolicyValue,
    ProposalChoice, ProposalDecision, Proposer, QuestionAnswerer, Refusal, Refused, Reply, RequestKey, Requirement,
    ResourceName, ResourceRole, ResourceScope, RestoreBound, ResultsWake, Retention, Role, Running, STORED_NAME_BYTES,
    Seen, Setting, SettingDetail, SettingFault, SettingMember, SettingRule, SignInRedirectWhy, Signer, Spec, Stored,
    Symbol, TableFull, TaskExecutor, TemplateBudget, TemplateDeadline, TemplateExecutor, TemplateOverride, Tracking,
    USES, Use, Verdict, WakePolicy, WakeRule, Whom, Why, amendment_bytes, authority_bytes, is_name, member_bytes,
    name_rule, operations, policy_bytes, policy_change_bytes, remap_operation_models, requirements_bytes, same_name,
    valid_model_names,
};

/// Setting names and their checks, on the same paths the child uses.
pub mod settings {
    pub use jig_domain_people::settings::{NAME_BYTES, is_name};
    pub use jig_domain_people::{name_rule, same_name};
}
