//! Durable engine categories and complete refusal facts; client/domain/contract/answers.md, 1.
use super::Words;
use crate::words::phrases::jig::JigPhrase;
use jig_client::contract::{AdmissionLimit, CurrentHold, HeldRole, Limit, Malformed, Moved, NameRule, Refusal};
use jig_client::words::{RefusalWord, Word};
use skein_ui::Builder;
use skein_ui::phrases::Hole;
impl Words {
    /// Say the supplied refusal, never deriving permission or numerical limits.
    pub fn refusal(&self, b: &mut Builder, refusal: &Refusal, text_limit: u32) {
        match refusal {
            Refusal::NotRequester { person } | Refusal::NotAPerson { party: person } => {
                self.text(b, JigPhrase::Word(Word::refusal(refusal)), &[Hole::Number(*person)]);
            }
            Refusal::QuestionAnswered { question, by } => self.text(
                b,
                JigPhrase::Word(Word::refusal(refusal)),
                &[Hole::Number(*question), Hole::Number(by.number())],
            ),
            Refusal::Recipe { words } => {
                self.text(b, JigPhrase::Word(Word::Refusal(RefusalWord::Judged)), &[Hole::Name(words.clone())]);
            }
            Refusal::Judged { why, .. } => self.text(
                b,
                JigPhrase::Word(Word::Refusal(RefusalWord::Judged)),
                &[Hole::Name(skein_lib::bytes::copy_of(why.bytes()))],
            ),
            Refusal::Forgotten { oldest } => {
                self.text(b, JigPhrase::SettingsForgotten, &[Hole::Number(u64::from(*oldest))]);
            }
            Refusal::Stale(value) => self.text(b, JigPhrase::SettingsStale, &[Hole::Number(u64::from(value.newest))]),
            Refusal::Full(value) => self.full_refusal(b, value),
            Refusal::LiveTasks { tasks, more } => {
                let head = self.say_word(Word::refusal(refusal), &[]);
                let capacity = head
                    .len()
                    .checked_add(tasks.as_slice().len().checked_mul(23).expect("named roots fit"))
                    .expect("bounded refusal text")
                    .checked_add(32)
                    .expect("more suffix fits");
                let mut text = skein_lib::Writer::new(capacity);
                text.put(&head).expect("refusal phrase fits");
                let mut first = true;
                for task in tasks {
                    text.put(if first { b" T" } else { b", T" }).expect("task prefix fits");
                    text.put(skein_lib::Decimal::of(*task).as_bytes()).expect("task number fits");
                    first = false;
                }
                if *more != 0 {
                    text.put(b", and ").expect("more prefix fits");
                    text.put(skein_lib::Decimal::of(u64::from(*more)).as_bytes()).expect("more number fits");
                    text.put(b" more").expect("more suffix fits");
                }
                b.text(skein_ui::Run::Plain, &text.finish());
            }
            Refusal::Circle { tasks, cut } => self.circle_refusal(b, tasks, *cut),
            Refusal::Dependency { dependency, how } => self.dependency_refusal(b, *dependency, *how),
            Refusal::Kept { pending } => {
                self.text(b, JigPhrase::KeptAnswer, &[]);
                for task in pending {
                    self.text(b, JigPhrase::KeptUntil, &[Hole::Number(*task)]);
                }
            }
            Refusal::NameTaken => self.text(b, JigPhrase::NameTaken, &[]),
            Refusal::Malformed { at, why } => self.malformed(b, *at, *why),
            Refusal::Role { held } => {
                self.text(b, JigPhrase::Word(Word::Refusal(RefusalWord::Role)), &[]);
                self.held_role(b, *held);
            }
            Refusal::Taken { by } => {
                self.text(b, JigPhrase::Word(Word::Refusal(RefusalWord::Taken)), &[Hole::Number(*by)]);
            }
            Refusal::NotWaiting => self.text(b, JigPhrase::Word(Word::Refusal(RefusalWord::NotWaiting)), &[]),
            Refusal::NoFurther => self.text(b, JigPhrase::Word(Word::Refusal(RefusalWord::NoFurther)), &[]),
            Refusal::Authority { lacking, proposable } => {
                self.lacking(b, lacking);
                if let Some(false) = proposable {
                    self.text(b, JigPhrase::NobodyMayAccept, &[]);
                }
            }
            Refusal::Limit { which } => self.limit(b, *which),
            Refusal::Moved { now, what } => self.moved_refusal(b, *now, what, text_limit),
            Refusal::Ended { how } => self.ending(b, how),
            Refusal::Account { account, .. } => {
                self.text(b, JigPhrase::Word(Word::refusal(refusal)), &[Hole::Number(u64::from(*account))]);
            }
            Refusal::SignInRedirect { .. }
            | Refusal::AccountMove { .. }
            | Refusal::Provider
            | Refusal::Unknown
            | Refusal::NoEscalationHolder
            | Refusal::ProgramNameReserved
            | Refusal::NoTerminal
            | Refusal::LoginUnderWay
            | Refusal::NotLending
            | Refusal::NotOffered
            | Refusal::Unlinked { .. }
            | Refusal::Concluded { .. }
            | Refusal::KeyConflict => self.text(b, JigPhrase::Word(Word::refusal(refusal)), &[]),
            Refusal::Llm { model, .. } => {
                self.text(b, JigPhrase::Word(Word::Refusal(RefusalWord::Llm)), &[super::name(model.bytes())]);
            }
        }
    }
    fn dependency_refusal(&self, b: &mut Builder, dependency: u64, how: jig_client::contract::TaskStatus) {
        let phrase = match how {
            jig_client::contract::TaskStatus::Done => JigPhrase::DependencyDone,
            jig_client::contract::TaskStatus::Failed => JigPhrase::DependencyFailed,
            jig_client::contract::TaskStatus::Cancelled => JigPhrase::DependencyCancelled,
        };
        self.text(b, phrase, &[Hole::Number(dependency)]);
    }
    fn full_refusal(&self, b: &mut Builder, value: &jig_client::contract::RefusalFull) {
        self.text(b, JigPhrase::SettingsFull, &[Hole::Number(u64::from(value.revision))]);
        for task in &value.tasks {
            self.text(b, JigPhrase::SettingsFullTask, &[Hole::Number(*task)]);
        }
        self.text(b, JigPhrase::SettingsFullMore, &[Hole::Number(u64::from(value.more))]);
    }
    fn circle_refusal(&self, b: &mut Builder, tasks: &skein_lib::List<u64>, cut: bool) {
        self.text(b, JigPhrase::CircleRefused, &[]);
        for task in tasks {
            self.text(b, JigPhrase::CircleWaitsFor, &[Hole::Number(*task)]);
        }
        if cut {
            self.text(b, JigPhrase::TaskListsCut, &[]);
        }
    }
    fn moved_refusal(&self, b: &mut Builder, now: jig_client::contract::Revision, what: &Moved, text_limit: u32) {
        let phrase = match what {
            Moved::Hold { .. } | Moved::PlacedHold { .. } => JigPhrase::MovedHold,
            Moved::Spec => JigPhrase::MovedSpec,
            Moved::PersonTask => JigPhrase::MovedPerson,
            Moved::Note => JigPhrase::MovedNote,
            Moved::Waiting => JigPhrase::MovedWaiting,
        };
        self.text(b, phrase, &[]);
        self.text(b, JigPhrase::Revision, &[Hole::Number(now.value)]);
        match what {
            Moved::Hold { reason } => {
                if let Some(reason) = reason {
                    match reason {
                        CurrentHold::Document(reason) => self.hold_fact(b, reason, text_limit),
                        CurrentHold::Reason(reason) => self.hold_category(b, *reason),
                    }
                }
            }
            Moved::PlacedHold { .. } | Moved::Spec | Moved::PersonTask | Moved::Note | Moved::Waiting => {}
        }
    }
    fn malformed(&self, b: &mut Builder, at: u32, why: Malformed) {
        let position = [Hole::Number(u64::from(at))];
        match why {
            Malformed::Running => self.text(b, JigPhrase::MalformedRunning, &[]),
            Malformed::SettingsUnchanged => self.text(b, JigPhrase::SettingsUnchanged, &[]),
            Malformed::Settings(value) => {
                use jig_client::contract::SettingFault;
                self.setting(b, &value.setting);
                let phrase = match value.fault {
                    SettingFault::Range => {
                        self.setting_range(b, &value.setting);
                        return;
                    }
                    SettingFault::Name => Self::setting_name_fault(value.setting),
                    SettingFault::Linked => JigPhrase::SettingFaultLinked,
                    SettingFault::Accounts => JigPhrase::SettingFaultAccounts,
                    SettingFault::Shape => JigPhrase::SettingFaultShape,
                    SettingFault::Count => JigPhrase::SettingFaultCount,
                    SettingFault::Reference => JigPhrase::SettingFaultReference,
                    SettingFault::Rules => JigPhrase::SettingFaultRules,
                    SettingFault::Budget => JigPhrase::SettingFaultBudget,
                    SettingFault::Cadence => JigPhrase::SettingFaultCadence,
                    SettingFault::Grace => JigPhrase::SettingFaultGrace,
                    SettingFault::Judged => JigPhrase::SettingFaultJudged,
                    SettingFault::Owner => JigPhrase::SettingFaultOwner,
                };
                self.text(b, phrase, &[]);
            }
            Malformed::Name(rule) => {
                let phrase = match rule {
                    NameRule::Empty => JigPhrase::NameEmpty,
                    NameRule::Long => JigPhrase::NameLong,
                    NameRule::Control => JigPhrase::NameControl,
                    NameRule::Space => JigPhrase::NameSpace,
                    NameRule::Digits => JigPhrase::NameDigits,
                    NameRule::Character => JigPhrase::NameCharacter,
                    NameRule::Reserved => JigPhrase::NameReserved,
                };
                self.text(b, phrase, &[]);
            }
            Malformed::ProjectMismatch => self.text(b, JigPhrase::MalformedProject, &position),
            Malformed::TwoAsAllowed => self.text(b, JigPhrase::MalformedTwoAsAllowed, &position),
            Malformed::Cadence => self.text(b, JigPhrase::MalformedCadence, &position),
            Malformed::EndedBy => self.text(b, JigPhrase::MalformedEndedBy, &position),
            Malformed::ConversationNotAgent => self.text(b, JigPhrase::MalformedConversation, &position),
            Malformed::Cycle => self.text(b, JigPhrase::MalformedCycle, &position),
            Malformed::ProposedAsAllowed => self.text(b, JigPhrase::MalformedProposedAsAllowed, &position),
        }
    }
    pub fn held_role(&self, b: &mut Builder, held: Option<HeldRole>) {
        match held {
            None => self.text(b, JigPhrase::NoHeldRole, &[]),
            Some(HeldRole::Owner) => self.text(b, JigPhrase::HeldOwner, &[]),
            Some(HeldRole::Maintainer) => self.text(b, JigPhrase::HeldMaintainer, &[]),
            Some(HeldRole::Member) => self.text(b, JigPhrase::HeldMember, &[]),
            Some(HeldRole::Observer) => self.text(b, JigPhrase::HeldObserver, &[]),
            Some(HeldRole::Policy { role }) => self.text(b, JigPhrase::HeldPolicy, &[Hole::Number(u64::from(role))]),
        }
    }
    fn limit(&self, b: &mut Builder, which: Limit) {
        match which {
            Limit::Admission { which } => self.engine_limit(b, which),
            Limit::LiveTasks { project, limit } => {
                self.text(b, JigPhrase::LimitLive, &[Hole::Number(u64::from(project)), Hole::Number(u64::from(limit))]);
            }
            Limit::Inbox { task, limit } => {
                self.text(b, JigPhrase::LimitInbox, &[Hole::Number(task), Hole::Number(u64::from(limit))]);
            }
            Limit::Words { limit } => self.text(b, JigPhrase::LimitWords, &[Hole::Number(u64::from(limit))]),
            Limit::Fields => self.text(b, JigPhrase::LimitFields, &[]),
            Limit::Records => self.text(b, JigPhrase::LimitRecords, &[]),
            Limit::Requests => self.text(b, JigPhrase::LimitRequests, &[]),
            Limit::Reads => self.text(b, JigPhrase::LimitReads, &[]),
            Limit::Watches => self.text(b, JigPhrase::LimitWatches, &[]),
            Limit::Objects => self.text(b, JigPhrase::LimitObjects, &[]),
        }
    }
    fn engine_limit(&self, b: &mut Builder, which: AdmissionLimit) {
        let phrase = match which {
            AdmissionLimit::Goals => JigPhrase::EngineLimitGoals,
            AdmissionLimit::Operations => JigPhrase::EngineLimitOperations,
            AdmissionLimit::Grace => JigPhrase::EngineLimitGrace,
            AdmissionLimit::Words => JigPhrase::EngineLimitWords,
            AdmissionLimit::Identity => JigPhrase::EngineLimitIdentity,
            AdmissionLimit::Roles => JigPhrase::EngineLimitRoles,
            AdmissionLimit::Arithmetic => JigPhrase::EngineLimitArithmetic,
            AdmissionLimit::Duplicate => JigPhrase::EngineLimitDuplicate,
            AdmissionLimit::Empty => JigPhrase::EngineLimitEmpty,
            AdmissionLimit::Batch => JigPhrase::EngineLimitBatch,
            AdmissionLimit::ProjectLiveTasks => JigPhrase::EngineLimitProjectLiveTasks,
            AdmissionLimit::LiveTasks => JigPhrase::EngineLimitLiveTasks,
            AdmissionLimit::Tree => JigPhrase::EngineLimitTree,
            AdmissionLimit::Depth => JigPhrase::EngineLimitDepth,
            AdmissionLimit::Delegates => JigPhrase::EngineLimitDelegates,
            AdmissionLimit::Subscription => JigPhrase::EngineLimitSubscription,
            AdmissionLimit::Dependencies => JigPhrase::EngineLimitDependencies,
            AdmissionLimit::Cycle => JigPhrase::EngineLimitCycle,
            AdmissionLimit::Spec => JigPhrase::EngineLimitSpec,
            AdmissionLimit::Contract => JigPhrase::EngineLimitContract,
            AdmissionLimit::Authority => JigPhrase::EngineLimitAuthority,
            AdmissionLimit::Inputs => JigPhrase::EngineLimitInputs,
            AdmissionLimit::Attempts => JigPhrase::EngineLimitAttempts,
            AdmissionLimit::LiveDelegates => JigPhrase::EngineLimitLiveDelegates,
            AdmissionLimit::Restore => JigPhrase::EngineLimitRestore,
            AdmissionLimit::Read => JigPhrase::EngineLimitRead,
            AdmissionLimit::Turn => JigPhrase::EngineLimitTurn,
            AdmissionLimit::HoldKind => JigPhrase::EngineLimitHoldKind,
            AdmissionLimit::HoldTaken => JigPhrase::EngineLimitHoldTaken,
            AdmissionLimit::Holds => JigPhrase::EngineLimitHolds,
            AdmissionLimit::InboxFull => JigPhrase::EngineLimitInboxFull,
            AdmissionLimit::Notes => JigPhrase::EngineLimitNotes,
            AdmissionLimit::Revision => JigPhrase::EngineLimitRevision,
            AdmissionLimit::Question => JigPhrase::EngineLimitQuestion,
            AdmissionLimit::Priority => JigPhrase::EngineLimitPriority,
            AdmissionLimit::Policy => JigPhrase::EngineLimitPolicy,
            AdmissionLimit::Resource => JigPhrase::EngineLimitResource,
            AdmissionLimit::Service => JigPhrase::EngineLimitService,
            AdmissionLimit::Accounts => JigPhrase::EngineLimitAccounts,
            AdmissionLimit::HolderAccounts => JigPhrase::EngineLimitHolderAccounts,
            AdmissionLimit::Sources => JigPhrase::EngineLimitSources,
            AdmissionLimit::Projects => JigPhrase::EngineLimitProjects,
            AdmissionLimit::SignIns => JigPhrase::EngineLimitSignIns,
            AdmissionLimit::PlacedHolds => JigPhrase::EngineLimitPlacedHolds,
            AdmissionLimit::ProjectPlacedHolds => JigPhrase::EngineLimitProjectPlacedHolds,
            AdmissionLimit::PartyPlacedHolds => JigPhrase::EngineLimitPartyPlacedHolds,
            AdmissionLimit::Exemptions => JigPhrase::EngineLimitExemptions,
            AdmissionLimit::SettingsProposals => JigPhrase::EngineLimitSettingsProposals,
        };
        self.text(b, phrase, &[]);
    }
}

impl Words {
    fn setting_name_fault(setting: jig_client::contract::Setting) -> JigPhrase {
        use jig_client::contract::{STOCK_NUMBERS, Setting};
        match setting {
            Setting::Charter(n) if n.number > STOCK_NUMBERS => JigPhrase::SettingNameCharter,
            Setting::Template(n) if n.number > STOCK_NUMBERS => JigPhrase::SettingNameTemplate,
            Setting::Policy(n) if n.number > STOCK_NUMBERS => JigPhrase::SettingNamePolicy,
            Setting::Charter(_)
            | Setting::Template(_)
            | Setting::Policy(_)
            | Setting::Model(_)
            | Setting::Worker(_)
            | Setting::Provider(_)
            | Setting::Application { .. }
            | Setting::ProjectPolicy { .. }
            | Setting::Rules
            | Setting::Limits => JigPhrase::SettingNameStock,
        }
    }

    fn setting_range(&self, b: &mut Builder, setting: &jig_client::contract::Setting) {
        use jig_client::contract::{NUMBERS, STOCK_NUMBERS, Setting};
        let (number, stock, past) = match *setting {
            Setting::Charter(n) => (n.number, JigPhrase::SettingRangeCharterStock, JigPhrase::SettingRangeCharterPast),
            Setting::Template(n) => {
                (n.number, JigPhrase::SettingRangeTemplateStock, JigPhrase::SettingRangeTemplatePast)
            }
            Setting::Policy(n) => (n.number, JigPhrase::SettingRangePolicyStock, JigPhrase::SettingRangePolicyPast),
            Setting::Model(n) => (n.number, JigPhrase::SettingRangeModelStock, JigPhrase::SettingRangeModelPast),
            Setting::Worker(n) | Setting::Provider(n) => {
                (n.number, JigPhrase::SettingRangeStock, JigPhrase::SettingRangePast)
            }
            Setting::Application { number, .. } => (number, JigPhrase::SettingRangeStock, JigPhrase::SettingRangePast),
            Setting::ProjectPolicy { project } => (project, JigPhrase::SettingRangeStock, JigPhrase::SettingRangePast),
            Setting::Rules | Setting::Limits => (0, JigPhrase::SettingRangeStock, JigPhrase::SettingRangePast),
        };
        let phrase = if number <= STOCK_NUMBERS { stock } else { past };
        self.text(
            b,
            phrase,
            &[
                Hole::Number(u64::from(STOCK_NUMBERS)),
                Hole::Number(u64::from(STOCK_NUMBERS.checked_add(1).expect("deployment range starts after stock"))),
                Hole::Number(u64::from(NUMBERS)),
            ],
        );
    }
    pub(super) fn setting(&self, b: &mut Builder, setting: &jig_client::contract::Setting) {
        use jig_client::contract::Setting;
        match *setting {
            Setting::Charter(n) => {
                self.text(b, JigPhrase::SettingCharter, &[Hole::Number(u64::from(n.number))]);
            }
            Setting::Template(n) => {
                self.text(b, JigPhrase::SettingTemplate, &[Hole::Number(u64::from(n.number))]);
            }
            Setting::ProjectPolicy { project } => {
                self.text(b, JigPhrase::SettingProjectPolicy, &[Hole::Number(u64::from(project))]);
            }
            Setting::Policy(n) => self.text(b, JigPhrase::SettingPolicy, &[Hole::Number(u64::from(n.number))]),
            Setting::Application { kind, scope, number } => self.text(
                b,
                JigPhrase::SettingApplication,
                &[Hole::Number(u64::from(kind)), Hole::Number(u64::from(scope)), Hole::Number(u64::from(number))],
            ),
            Setting::Model(n) => {
                let number = skein_lib::Decimal::of(u64::from(n.number));
                let text = skein_lib::bytes::concat(&[b"Model ", number.as_bytes()]);
                b.text(skein_ui::Run::Plain, &text);
            }
            Setting::Limits => self.text(b, JigPhrase::SettingLimits, &[]),
            Setting::Worker(n) => {
                let number = skein_lib::Decimal::of(u64::from(n.number));
                let text = skein_lib::bytes::concat(&[b"Worker ", number.as_bytes()]);
                b.text(skein_ui::Run::Plain, &text);
            }
            Setting::Provider(n) => {
                let number = skein_lib::Decimal::of(u64::from(n.number));
                let text = skein_lib::bytes::concat(&[b"Provider ", number.as_bytes()]);
                b.text(skein_ui::Run::Plain, &text);
            }
            Setting::Rules => self.text(b, JigPhrase::SettingRules, &[]),
        }
    }
}
