//! Largest values at the ceilings, or at the largest clamp under the encoded cap.
//! Decoded bounds come from the generated types; the drift test pins their 64-bit ceiling bounds.

use skein_codec::Record;
use skein_codec_memory::family;

const CAP: u64 = 64 * 1024 * 1024;

#[expect(clippy::too_many_lines, reason = "one dispatch per schema root and one clamp per named limit")]
#[test]
fn largest_roots_stay_within_decoded_bounds() {
    family!(
        CAP,
        temper_client_protocol_wire::CLIENT_SCHEMA,
        temper_client_protocol_wire::v1,
        roots [
            Trials,
            Approvals,
            Dismissals,
            Dials,
            Suggestion,
            Decisions,
            Devices,
            FindingAnswer,
            Requesting,
            Forges,
            Bases,
            SettingAnswer,
            ProposalItemsAnswer,
            CharterWords,
            ProjectWords,
            StockWay,
            WaysPanel,
            ViewAnswer,
            HistoryAnswer,
            MilestoneAnswer,
            LimitsAnswer,
            LimitHoldsAnswer,
            Ways,
            Reading,
            WaysBatchAnswer,
            Offers,
            CopyWorkSuggestion,
            Chats,
            HandedFileAnswer,
            TaskDetailsAnswer,
            DocumentsShowAnswer,
            DocumentsVersionsAnswer,
            CopyChangesAnswer,
            PlaygroundAnswer,
            DeploymentAnswer,
            ProgramEnvironmentAnswer,
            LandingPanel,
            LandingsPanel,
            ProjectStatus,
            Watching,
            GoalPart,
            ChatPart,
            MilestonePart,
            ChangePart,
            NeedPart,
            WorkPart,
            ChangesPanel,
            ChangePanel,
            Answer,
            LandingRule,
            ForgeCharter,
            TemplateGoal,
            QuestionsRoute,
            ProjectQuestions,
            SettingsLandingWay,
            SettingsLandingWait,
            SettingsFlakes,
            RepairSettings,
            ProjectLanding,
            SettingsGate,
            SettingsTier,
            RepositoryGates,
            ProjectGates,
            ProjectWays,
            Dependency,
            FollowsPanel,
            ProjectAreas,
            ProjectTriager,
            Welcome,
            StatusAgent,
            RunConfinement,
            Findings,
            AgentFigures,
            LimitOverrides,
        ]
    );
    family!(
        CAP,
        temper_client_protocol_wire::PUBLIC_SCHEMA,
        temper_client_protocol_wire::public_v1,
        roots [
            PublicChange,
            PublicLandings,
            PublicLanding,
        ]
    );
    family!(
        CAP,
        temper_protocol_records::SCHEMA,
        temper_protocol_records::v1,
        roots [
            Stored,
            Pasted,
        ]
    );
    family!(
        CAP,
        temper_protocol_store::OWNER_SET.families.first().expect("store family").current,
        temper_protocol_store::v25,
        roots [
            AnswerName,
            DirectoryEntry,
            Comment,
            Review,
            Status,
            Remark,
            File,
            FormedGate,
            LandingFollow,
            SettingsLandingWay,
            SettingsFlakes,
            SettingsCombine,
            RepairSettings,
            SettingsTier,
            RepositoryGates,
            Suggestion,
            DocumentFile,
            Row,
        ]
    );
    family!(
        CAP,
        temper_protocol_worker_wire::SCHEMA,
        temper_protocol_worker_wire::v1,
        roots [
            Items,
            JobSpec,
            Left,
            Guides,
            Saved,
            Preparation,
            Identity,
            Ask,
            Answer,
            FinishRequest,
            WriteRequest,
            PublishWaysResult,
            FinishAnswer,
            TrialRequest,
            TrialResult,
            LandRequest,
            LandAnswer,
            WarmRequest,
            WarmResult,
            Bases,
        ]
    );
}
