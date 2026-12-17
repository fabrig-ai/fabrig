//! Admission at the service boundary: new work waits at the watermark,
//! while completions of admitted work are always taken (skein's
//! `programming-model.md`, 7.1).
use crate::boundary::{Event, Link, PartyInput, WorkerInput};
use jig_domain_core::engine::Class;
use temper_engine_domain_forge as forge;

/// Whether an input finishes or advances work the root already admitted,
/// so that it is taken at any backlog (domain/root.md, 4). New work (a
/// worker's call, a party's request, a credential, a restart, a forge's
/// binding, installation or hint) waits at the watermark.
#[must_use]
#[expect(
    clippy::too_many_lines,
    reason = "one exhaustive classification makes each new boundary variant a compile-time decision"
)]
pub fn completes(event: &Event) -> bool {
    match event {
        Event::Store(_)
        | Event::Released(_)
        | Event::LimitsRaised
        | Event::Resume
        | Event::Account(_)
        | Event::Setup { .. }
        | Event::Stop
        | Event::Party(
            PartyInput::Unwatch { .. }
            | PartyInput::Delivered { .. }
            | PartyInput::StreamDelivered { .. }
            | PartyInput::ProcedureStep { .. },
        ) => true,
        Event::Party(
            PartyInput::PublicRead { .. }
            | PartyInput::Whose { .. }
            | PartyInput::Renew { .. }
            | PartyInput::Act { .. }
            | PartyInput::SignOut { .. }
            | PartyInput::Application { .. }
            | PartyInput::StartRecurring { .. }
            | PartyInput::Period { .. }
            | PartyInput::SignedIn { .. }
            | PartyInput::ForgeRead { .. }
            | PartyInput::Read { .. }
            | PartyInput::Watch { .. }
            | PartyInput::WatchRun { .. },
        )
        | Event::Credential { .. }
        | Event::Restart { .. } => false,
        Event::Worker(worker) => worker_completes(worker),
        Event::Forge(event) => match event.as_ref() {
            forge::Event::Bind { .. } | forge::Event::Installation { .. } | forge::Event::Hint { .. } => false,
            forge::Event::LimitsRaised
            | forge::Event::ReadHistory { .. }
            | forge::Event::HistoryLoaded { .. }
            | forge::Event::HistoryUnloaded { .. }
            | forge::Event::Signed { .. }
            | forge::Event::MakingStarted { .. }
            | forge::Event::MakingCopying { .. }
            | forge::Event::MakingMade { .. }
            | forge::Event::MakingStopped { .. }
            | forge::Event::MakingAdopt { .. }
            | forge::Event::MakingAsked { .. }
            | forge::Event::MakingActed { .. }
            | forge::Event::MakingAgain { .. }
            | forge::Event::OrderLanding { .. }
            | forge::Event::Landing { .. }
            | forge::Event::TrainRefusal { .. }
            | forge::Event::HoldRefusedMembers { .. }
            | forge::Event::VetoLanding { .. }
            | forge::Event::DeferLandingMerge { .. }
            | forge::Event::StepLanding { .. }
            | forge::Event::TierWords { .. }
            | forge::Event::TierTask { .. }
            | forge::Event::TierRefused { .. }
            | forge::Event::StepTier { .. }
            | forge::Event::VetoTier { .. }
            | forge::Event::Settle
            | forge::Event::AppRecorded { .. }
            | forge::Event::PlaygroundFailed { .. }
            | forge::Event::ResetActAnswered { .. }
            | forge::Event::SecretsErased { .. }
            | forge::Event::BoxRemoved { .. }
            | forge::Event::BoxClosed
            | forge::Event::ConnectAnswered { .. }
            | forge::Event::AccessAnswered { .. }
            | forge::Event::ReachableAnswered { .. }
            | forge::Event::AcceptAnswered { .. }
            | forge::Event::InstallAnswered { .. }
            | forge::Event::LinkStarted { .. }
            | forge::Event::LinkFinished { .. }
            | forge::Event::WayEnded { .. }
            | forge::Event::ConnectEnded { .. }
            | forge::Event::Owner { .. }
            | forge::Event::PersonOf { .. }
            | forge::Event::BotLogin { .. }
            | forge::Event::SetUpAnswered { .. }
            | forge::Event::FirstMade { .. }
            | forge::Event::FirstFailed { .. }
            | forge::Event::Connection { .. }
            | forge::Event::Fetched { .. }
            | forge::Event::StatusTask { .. }
            | forge::Event::StatusRefused { .. }
            | forge::Event::StatusHeard { .. }
            | forge::Event::AddDevice { .. }
            | forge::Event::LinkAccount { .. }
            | forge::Event::RemoveDevice { .. }
            | forge::Event::Pushed { .. }
            | forge::Event::SetDial { .. }
            | forge::Event::Overturn { .. }
            | forge::Event::Decided { .. }
            | forge::Event::Looked { .. }
            | forge::Event::Dismiss { .. }
            | forge::Event::Attend { .. }
            | forge::Event::Application { .. }
            | forge::Event::ApplicationAnswered { .. }
            | forge::Event::ForgetProjection { .. }
            | forge::Event::PlanDocument { .. }
            | forge::Event::PlanBrief { .. }
            | forge::Event::GatherPlanned { .. }
            | forge::Event::GatherBrief { .. }
            | forge::Event::GatherBriefHeld { .. }
            | forge::Event::CutBrief { .. }
            | forge::Event::TakeBrief { .. }
            | forge::Event::DropBrief { .. }
            | forge::Event::Adopt { .. }
            | forge::Event::TakeAdoption { .. }
            | forge::Event::Ask(_)
            | forge::Event::Released(_)
            | forge::Event::ForgetAdoption { .. }
            | forge::Event::Names { .. }
            | forge::Event::Rename { .. }
            | forge::Event::Unnamed { .. }
            | forge::Event::Hold { .. }
            | forge::Event::ResourceHold { .. }
            | forge::Event::HoldGoal { .. }
            | forge::Event::Claim { .. }
            | forge::Event::FileUpload { .. }
            | forge::Event::CopyAssigned { .. }
            | forge::Event::CopyAnswered { .. }
            | forge::Event::StartDocuments { .. }
            | forge::Event::DocumentsAnswered { .. }
            | forge::Event::Answered { .. }
            | forge::Event::Finished { .. }
            | forge::Event::Lost { .. }
            | forge::Event::KeepProposedEffect { .. }
            | forge::Event::DropProposedEffect { .. }
            | forge::Event::Enqueue { .. }
            | forge::Event::EnqueueCall { .. }
            | forge::Event::DropProjection { .. }
            | forge::Event::KeepProjection { .. }
            | forge::Event::Project { .. }
            | forge::Event::FailProjection { .. }
            | forge::Event::ProjectDesired { .. }
            | forge::Event::DropChange { .. }
            | forge::Event::DropErased { .. }
            | forge::Event::Change { .. }
            | forge::Event::Priority { .. }
            | forge::Event::QueueRepairStarted { .. }
            | forge::Event::Delegated { .. }
            | forge::Event::DelegateAdmissionRefused { .. }
            | forge::Event::LandVeto { .. }
            | forge::Event::DelegateRefused { .. }
            | forge::Event::WaitsRefused { .. }
            | forge::Event::DelegateResult { .. }
            | forge::Event::DependenciesMet { .. }
            | forge::Event::RelayRefused { .. }
            | forge::Event::Relayed { .. }
            | forge::Event::StartConflicted { .. }
            | forge::Event::ReviewRequested { .. }
            | forge::Event::OwnerAskLinked { .. }
            | forge::Event::RuleApprovalLinked { .. }
            | forge::Event::OwnerAskUnavailable { .. }
            | forge::Event::OwnerAskEnded { .. }
            | forge::Event::ReviewsChanged { .. }
            | forge::Event::RoomUnavailable { .. }
            | forge::Event::StepChange { .. }
            | forge::Event::SavedWork { .. }
            | forge::Event::Closer { .. }
            | forge::Event::CloserRelayed { .. }
            | forge::Event::ParkCloser { .. }
            | forge::Event::ReadCloserSelection { .. }
            | forge::Event::CheckCloser { .. }
            | forge::Event::ChangeEnding { .. }
            | forge::Event::RetireFailedChangeJob { .. }
            | forge::Event::ReleaseChange { .. }
            | forge::Event::GoalReleased { .. }
            | forge::Event::SettleEffects { .. }
            | forge::Event::Release { .. }
            | forge::Event::ContinueRelease { .. }
            | forge::Event::ContinueGoalBranch { .. }
            | forge::Event::RetryGoalBranch { .. }
            | forge::Event::ReleaseProjection { .. }
            | forge::Event::Committed { .. }
            | forge::Event::Resolve { .. }
            | forge::Event::Withdraw { .. }
            | forge::Event::VetoChange { .. }
            | forge::Event::Subscribe { .. }
            | forge::Event::Unsubscribe { .. }
            | forge::Event::Client(_)
            | forge::Event::Restore { .. }
            | forge::Event::Restored { .. }
            | forge::Event::CatchUp
            | forge::Event::ProducedTitle { .. }
            | forge::Event::ProducedRaised { .. }
            | forge::Event::Follow { .. }
            | forge::Event::FollowChangeAmended { .. }
            | forge::Event::FollowAct { .. }
            | forge::Event::TierAct { .. }
            | forge::Event::JobHistory { .. }
            | forge::Event::JobSuspended { .. }
            | forge::Event::SetupPerson { .. }
            | forge::Event::PlaceChosen { .. }
            | forge::Event::Milestone { .. }
            | forge::Event::WayCaughtUp { .. } => true,
        },
    }
}

fn worker_completes(worker: &WorkerInput) -> bool {
    match worker {
        WorkerInput::Call { .. } | WorkerInput::Ask { .. } => false,
        WorkerInput::Asked { .. }
        | WorkerInput::Opened { .. }
        | WorkerInput::DecodedSettingsNote { .. }
        | WorkerInput::RenderedHostCall { .. }
        | WorkerInput::Link {
            link: Link::Hello { .. } | Link::HelloWithBases { .. } | Link::Lost | Link::Mismatch | Link::Ended { .. },
            ..
        } => true,
        WorkerInput::Link { link: Link::Up { up, .. }, .. } => !up.new_work(),
        WorkerInput::Link { link: Link::Decoded(input), .. } => input.class() == Class::Taken,
    }
}
