//! The landing's prepare job spec and result translation.
use alloc::boxed::Box;
use jig_domain_core_vocabulary::tasks;
use skein_forge::api;
use skein_json::writer::{Encoder, Limits};
use skein_lib::List;
use temper_engine_domain_forge::{self as forge, LandingCombine as Combine, commit_text, routing::append};
use temper_protocol_worker_wire::v1::{self, Record};

#[derive(Debug)]
pub struct PrepareMember {
    pub number: u64,
    pub branch: Box<[u8]>,
    pub prefix: Box<[u8]>,
    pub head: api::Commit,
    pub message: Box<[u8]>,
    pub squash: Box<[u8]>,
    pub combine: Combine,
    pub head_trailers: bool,
}
#[derive(Debug)]
pub struct PrepareRequest {
    pub repository: Box<[u8]>,
    pub main: api::Commit,
    pub from: api::Commit,
    pub combine: Combine,
    pub train_upstream: Option<api::Commit>,
    pub members: Box<[PrepareMember]>,
}

/// Assemble the unprepared suffix of the landing into the job's request.
#[must_use]
pub fn request(
    forge: &forge::Domain,
    task: u64,
    limit: u32,
    head_trailers: &[forge::LandingHeadTrailers],
) -> Option<PrepareRequest> {
    let row = forge.landing(task)?;
    let first = row.landing.members.first()?;
    let provider = api::Repository { forge: first.repository.forge, repository: first.repository.repository };
    let repository = forge.repository(provider)?;
    let mut base = None;
    for member in &row.landing.members {
        if member.left.is_none() && member.landed.is_none() {
            base = member.base;
            break;
        }
    }
    let base = base?;
    let main = row.landing.branch == repository.landing;
    let combine = train_combine(forge, row.landing.project, main);
    let mut from = base;
    let mut members = List::with_capacity(limit);
    for (index, member) in row.landing.members.iter().enumerate() {
        if member.left.is_some() || member.landed.is_some() {
            continue;
        }
        if let Some(prefix) = member.candidate {
            from = prefix;
            continue;
        }
        let change = forge.change(member.change)?;
        let mut member_combine = combine;
        if let Some(way) = &change.way_policy
            && let Some(share) = &way.share
            && let Some(own) = share.combine
        {
            member_combine = own;
        }
        let head = member.head?;
        let position = u16::try_from(index).expect("bounded members");
        let mut trailers = b"".as_slice();
        for read in head_trailers {
            if read.member == position {
                trailers = &read.block;
                break;
            }
        }
        let messages = member_messages(change, head, member.pull, main, trailers, member_combine);
        members
            .push(PrepareMember {
                number: u64::try_from(index).ok()?.checked_add(1)?,
                branch: change.branch.clone(),
                prefix: member.branch.clone(),
                head,
                message: messages.message,
                squash: messages.squash,
                combine: member_combine,
                head_trailers: messages.head_trailers,
            })
            .ok()?;
    }
    if members.is_empty() {
        return None;
    }
    Some(PrepareRequest {
        repository: repository.name.clone(),
        main: base,
        from,
        combine,
        train_upstream: row.landing.round.upstream,
        members: members.into_boxed(),
    })
}

struct MemberMessages {
    message: Box<[u8]>,
    squash: Box<[u8]>,
    head_trailers: bool,
}

fn member_messages(
    change: &forge::ChangeRow,
    head: api::Commit,
    pull: Option<u64>,
    main: bool,
    trailers: &[u8],
    combine: Combine,
) -> MemberMessages {
    use temper_protocol_member_message::{Kind, Member, commit_message};
    let member = Member {
        title: &change.title,
        words: &change.report,
        change: change.task,
        pull,
        head,
        goal: change.goal,
        head_trailers: trailers,
    };
    MemberMessages {
        message: commit_message(&member, Kind::Merge { into_main: main }),
        squash: commit_message(&member, Kind::Squash),
        head_trailers: combine == Combine::Squash
            && temper_protocol_member_message::trailers(&change.report).is_empty(),
    }
}

/// One direct member uses the train's combination and messages.
#[must_use]
pub fn land_request(
    forge: &forge::Domain,
    change: &forge::ChangeRow,
    tip: api::Commit,
    upstream: Option<api::Commit>,
) -> Option<forge::jobs::LandRequest> {
    use forge::jobs::{Land, LandCombine, LandMember, LandRequest};
    let repository = forge.repository(change.repository)?;
    let main = change.base == repository.landing;
    let combine = train_combine(forge, repository.project, main);
    let head = change.change.state.pinned_head()?;
    let messages = member_messages(change, head, None, main, b"", combine);
    Some(LandRequest {
        branch: change.base.clone(),
        tip,
        land: Land::Member(LandMember {
            change: change.task,
            head,
            message: messages.message,
            squash: messages.squash,
            combine: match combine {
                Combine::Merge => LandCombine::Merge,
                Combine::Squash => LandCombine::Squash,
            },
            head_trailers: messages.head_trailers,
            upstream,
        }),
    })
}

fn train_combine(forge: &forge::Domain, project: u32, main: bool) -> Combine {
    use crate::project_ways::{file_combine, landing_combine};

    if let Some((_, _, methods)) = file_combine(forge, project) {
        return landing_combine(if main { methods.main } else { methods.other });
    }
    if main { Combine::Merge } else { Combine::Squash }
}

/// Encode the built-in prepare job's bounded spec, with no external command.
#[must_use]
pub fn spec(request: &PrepareRequest, bound: u32) -> Option<Box<[u8]>> {
    let limits = Limits { depth: 4, length: bound };
    let mut measure = Encoder::measure(&limits);
    encode(&mut measure, request);
    let length = measure.measured().ok()?;
    let mut json = Encoder::write(length, &limits);
    encode(&mut json, request);
    let spec = v1::JobSpec {
        command: Box::new([]),
        request: json.finish(),
        refusal: false,
        result: temper_protocol_worker_wire::DEFAULT_JOB_RESULT_BYTES,
        outdated: false,
    };
    if spec.measure(&v1::CEILINGS).ok()? > bound {
        return None;
    }
    spec.encode(&v1::CEILINGS).ok()
}
fn encode(json: &mut Encoder, request: &PrepareRequest) {
    json.object_start();
    json.key(b"version");
    json.unsigned(1);
    json.key(b"repository");
    json.string(&request.repository);
    json.key(b"main");
    json.string(&commit_text(&request.main));
    json.key(b"from");
    json.string(&commit_text(&request.from));
    json.key(b"combine");
    json.string(combine_text(request.combine));
    if let Some(upstream) = &request.train_upstream {
        json.key(b"train_upstream");
        json.string(&commit_text(upstream));
    }
    json.key(b"hooks");
    json.boolean(true);
    json.key(b"members");
    json.array_start();
    for member in &request.members {
        json.object_start();
        json.key(b"number");
        json.unsigned(member.number);
        json.key(b"branch");
        json.string(&member.branch);
        json.key(b"prefix");
        json.string(&member.prefix);
        json.key(b"head");
        json.string(&commit_text(&member.head));
        json.key(b"message");
        json.string(&member.message);
        json.key(b"squash");
        json.string(&member.squash);
        if member.combine != request.combine {
            json.key(b"combine");
            json.string(combine_text(member.combine));
        }
        if member.head_trailers {
            json.key(b"head_trailers");
            json.boolean(true);
        }
        json.object_end();
    }
    json.array_end();
    json.key(b"upstreams");
    json.array_start();
    json.array_end();
    json.key(b"gates");
    json.array_start();
    json.array_end();
    json.object_end();
}

fn combine_text(combine: Combine) -> &'static [u8] {
    match combine {
        Combine::Merge => b"merge",
        Combine::Squash => b"squash",
    }
}

/// Read the per-member outcomes from the first job result in the inbox.
#[must_use]
pub fn outcomes(inbox: &[tasks::Word], members: u32) -> Box<[forge::preparation::Prepared]> {
    for word in inbox {
        if word.kind == tasks::MessageKind::Result(tasks::ResultKind::Job) {
            return forge::preparation::outcomes(&word.words, members).unwrap_or(Box::new([]));
        }
    }
    Box::new([])
}

/// Take the first job result or escalation as the failure's words.
#[must_use]
pub fn failure(inbox: &[tasks::Word]) -> Box<[u8]> {
    for word in inbox {
        if word.kind == tasks::MessageKind::Result(tasks::ResultKind::Job) {
            return word.words.clone();
        }
        if let tasks::MessageKind::Escalation { .. } = word.kind {
            return word.words.clone();
        }
    }
    Box::from(b"job failed past its tries".as_slice())
}

/// Read the conflict file names in result order, or refuse an absent or malformed list.
#[must_use]
pub fn conflict_files(bytes: &[u8]) -> Option<Box<[u8]>> {
    let length = u32::try_from(bytes.len()).ok()?;
    let limits = skein_json::tokenizer::Limits { depth: 8, string: length, number: 20, chunk: 256, length };
    let document =
        skein_json::parse(bytes, &limits, &skein_json::document::Limits { tokens: length, text: length }).ok()?;
    let conflicts = document.member(0, b"conflicts")?;
    if document.token(conflicts)?.kind != skein_json::Kind::ArrayStart {
        return None;
    }
    let end = document.value_end(conflicts)?.checked_sub(1)?;
    let mut cursor = conflicts.checked_add(1)?;
    let mut words = List::with_capacity(8192);
    for at in conflicts.checked_add(1)?..end {
        if at != cursor {
            continue;
        }
        let files = document.member(at, b"files")?;
        if document.token(files)?.kind != skein_json::Kind::ArrayStart {
            return None;
        }
        for file in files.checked_add(1)?..document.value_end(files)?.checked_sub(1)? {
            let token = document.token(file)?;
            if token.kind != skein_json::Kind::String {
                return None;
            }
            if !words.is_empty() {
                append(&mut words, b", ");
            }
            append(&mut words, document.text(token)?);
        }
        cursor = document.value_end(at)?;
    }
    Some(words.into_boxed())
}

#[cfg(test)]
mod tests {
    use super::*;

    use forge::change_way::{ChangeShare, ChangeWay, WayRequirements};
    use forge::settings::{Asked, Edit, SizedValue, Value};
    use temper_engine_forge_world::{
        LIMITS, REPO, World, changes,
        landings::{LANDING, PROJECT, landing_row},
    };

    const MAIN: &[u8] = b"main";
    const SIDE: &[u8] = b"temper/7/g7";
    const HELD: &[u8] = b"offer = ['fast']\n[defaults]\ncombine = { other = 'merge' }\n";
    const DISTINCT: &[u8] = b"offer = ['fast']\n[defaults]\ncombine = { main = 'squash', other = 'merge' }\n";
    const OMITTED: &[u8] = b"offer = ['fast']\n";
    const HOME_COMMIT: api::Commit = [5; 32];
    const BASE: api::Commit = [1; 32];
    const HEAD: api::Commit = [2; 32];
    const TITLE: &[u8] = b"Change title";
    const FIRST_PULL: u64 = 1;
    const KIND_LANDING: u32 = 4;
    const START_REVISION: u64 = 1;
    const LIVE_REVISION: u64 = 2;

    fn keep_retired_landing(world: &mut World, revision: u64) {
        world.keep_settings(
            revision,
            &[Asked {
                kind: KIND_LANDING,
                scope: PROJECT,
                number: 1,
                edit: Edit::Set(SizedValue { size: 0, value: Value::Landing }),
            }],
        );
    }

    fn keep_home_revision(world: &mut World, file: Option<&[u8]>, read: bool) {
        let files = match file {
            Some(bytes) => Box::from([
                forge::DotTemperFile { path: b".temper/ways.toml".as_slice().into(), bytes: bytes.into() },
                forge::DotTemperFile {
                    path: b".temper/ways/fast.toml".as_slice().into(),
                    bytes: b"headline = 'Fast'\nstart = 'ask'\n[tasks.ask]\nexecutor = 'person'\n".as_slice().into(),
                },
            ]),
            None => Box::from([]),
        };
        let row = forge::DotTemperRevision {
            project: PROJECT,
            home: REPO,
            number: u64::from(read),
            commit: read.then_some(HOME_COMMIT),
            method: file.is_some(),
            delivery_hook: false,
            files,
            roles: Box::default(),
            observed: 2,
            // A later refusal kept these bytes and this commit in force.
            refused: Some(forge::DotTemperRefusal {
                commit: Some([6; 32]),
                observed: 2,
                words: b"read refused".as_slice().into(),
            }),
        };
        world.store_before_restart(forge::Stored::DotTemperRevision(row));
    }

    fn train(world: &mut World, into: &[u8], share: Option<Combine>) -> PrepareRequest {
        train_of(world, into, share, |_| {}, &[])
    }

    fn train_of(
        world: &mut World,
        into: &[u8],
        share: Option<Combine>,
        edit: impl FnOnce(&mut forge::ChangeRow),
        head_trailers: &[forge::LandingHeadTrailers],
    ) -> PrepareRequest {
        let mut change = changes::change_row();
        change.base = into.into();
        change.title = TITLE.into();
        change.pull = Some(FIRST_PULL);
        edit(&mut change);
        if let Some(combine) = share {
            change.way_policy = Some(Box::new(ChangeWay {
                producer: None,
                producer_recipe: None,
                producer_doing: None,
                landing: WayRequirements { ci: false, up_to_date: false, approvals: Box::default() },
                gates: Box::default(),
                rules: Box::default(),
                way: Some(b"fast".as_slice().into()),
                priority: None,
                share: Some(ChangeShare { alone: false, with: None, at_most: None, combine: Some(combine) }),
            }));
        }
        let mut row = landing_row(&change);
        row.landing.members[0].base = Some(BASE);
        row.landing.members[0].head = Some(HEAD);
        world.event(forge::Event::Restore { record: forge::Stored::Change(Box::new(change)) });
        world.event(forge::Event::Restore { record: forge::Stored::Landing(row) });
        super::request(world.domain(), LANDING, LIMITS.landing_members, head_trailers).expect("prepare request")
    }

    #[test]
    fn the_prepare_uses_the_home_pair_whole_for_each_target() {
        for (file, into, expected) in
            [(HELD, MAIN, Combine::Merge), (DISTINCT, MAIN, Combine::Squash), (DISTINCT, SIDE, Combine::Merge)]
        {
            let mut world = World::turn();
            world.adopt();
            keep_retired_landing(&mut world, START_REVISION);
            keep_home_revision(&mut world, Some(file), true);
            world.restart();
            assert_eq!(train(&mut world, into, None).combine, expected);
        }
    }

    #[test]
    fn without_a_file_pair_a_new_train_uses_the_stock_combine() {
        for (home, read, file, into, expected) in [
            (false, true, Some(HELD), MAIN, Combine::Merge),
            (true, false, None, SIDE, Combine::Squash),
            (true, true, None, MAIN, Combine::Merge),
            (true, true, Some(OMITTED), SIDE, Combine::Squash),
        ] {
            let mut world = World::turn();
            world.adopt();
            keep_retired_landing(&mut world, START_REVISION);
            let mut repository = world.domain().home(PROJECT).expect("fixture home").clone();
            repository.home = home;
            world.store_before_restart(forge::Stored::Repository(repository));
            keep_home_revision(&mut world, file, read);
            world.restart();
            keep_retired_landing(&mut world, LIVE_REVISION);
            assert_eq!(train(&mut world, into, None).combine, expected);
        }
    }

    #[test]
    fn a_members_messages_follow_its_target_its_words_and_the_heads_trailers() {
        const WORDS: &[u8] = b"Squashes each change.\n\nMore text.";
        const WITH_TRAILER: &[u8] = b"Squashes each change.\n\nMore text.\n\nLook-request: squash-trailers";
        const HEAD_TRAILERS: &[u8] = b"Look-request: usage-model-week\nLook-landed: usage-model-week";
        const GOAL: u64 = 92;
        let head = String::from_utf8(commit_text(&HEAD).into_vec()).expect("hex");
        let temper = |goal: &str| format!("Change: 51\nPull-request: {FIRST_PULL}\nHead: {head}{goal}");
        let intro = "Change title\n\nSquashes each change.\n\n";
        let goal = "\nGoal: 92";
        // (the branch it lands in, the producer's words, the trailers the round read from the head,
        // the combine, the merge message, the squash message, whether the worker is asked for the head's trailers)
        let cases = [
            // A goal branch's merge message names no goal, its squash does.
            (
                SIDE,
                WITH_TRAILER,
                "",
                Combine::Squash,
                temper(""),
                format!("Look-request: squash-trailers\n{}", temper(goal)),
                false,
            ),
            // Main's merge names the goal too.
            (
                MAIN,
                WITH_TRAILER,
                "",
                Combine::Merge,
                temper(goal),
                format!("Look-request: squash-trailers\n{}", temper(goal)),
                false,
            ),
            // Words with no trailers take the head's, and the worker is asked for them in case the round read none.
            (
                SIDE,
                WORDS,
                "head",
                Combine::Squash,
                temper(""),
                format!("{}\n{}", String::from_utf8_lossy(HEAD_TRAILERS), temper(goal)),
                true,
            ),
            (SIDE, WORDS, "", Combine::Squash, temper(""), temper(goal), true),
            // A merge never asks, whatever its words keep.
            (MAIN, WORDS, "", Combine::Merge, temper(goal), temper(goal), false),
        ];
        for (into, words, read, combine, message, squash, asks) in cases {
            let mut world = World::turn();
            world.adopt();
            keep_retired_landing(&mut world, START_REVISION);
            keep_home_revision(&mut world, None, true);
            world.restart();
            keep_retired_landing(&mut world, LIVE_REVISION);
            let block = [forge::LandingHeadTrailers { member: 0, block: HEAD_TRAILERS.into() }];
            let read: &[forge::LandingHeadTrailers] = if read.is_empty() { &[] } else { &block };
            let request = train_of(
                &mut world,
                into,
                None,
                |change| {
                    change.report = words.into();
                    change.goal = Some(GOAL);
                },
                read,
            );
            let [member] = request.members.as_ref() else { panic!("one member") };
            let at = String::from_utf8_lossy(into);
            assert_eq!(request.combine, combine, "{at}");
            assert_eq!(member.combine, combine, "{at}");
            assert_eq!(String::from_utf8_lossy(&member.message), format!("{intro}{message}"), "{at}");
            assert_eq!(String::from_utf8_lossy(&member.squash), format!("{intro}{squash}"), "{at}");
            assert_eq!(member.head_trailers, asks, "{at}: {}", String::from_utf8_lossy(words));
        }
    }

    #[test]
    fn a_share_spells_only_an_override_of_the_home_method() {
        const TRAIN_ONLY: u32 = 1;
        const TRAIN_AND_MEMBER: u32 = 2;
        const SPEC_BYTES: u32 = 16_384;
        for (share, count, tails) in [(Combine::Merge, TRAIN_ONLY, false), (Combine::Squash, TRAIN_AND_MEMBER, true)] {
            let mut world = World::turn();
            world.adopt();
            keep_home_revision(&mut world, Some(HELD), true);
            world.restart();
            let request = train(&mut world, MAIN, Some(share));
            let bytes = spec(&request, SPEC_BYTES).expect("bounded prepare");
            let decoded =
                v1::JobSpec::decode(&v1::CEILINGS, &mut skein_lib::Reader::new(&bytes)).expect("encoded spec");
            assert_eq!(skein_lib::bytes::count(&decoded.request, br#""combine":"#, u32::MAX), count);
            assert_eq!(skein_lib::bytes::find(&decoded.request, br#""combine":"squash""#).is_some(), tails);
            assert_eq!(skein_lib::bytes::find(&decoded.request, br#""head_trailers":true"#).is_some(), tails);
        }
    }

    fn request(head_trailers: bool) -> PrepareRequest {
        PrepareRequest {
            repository: b"repo".as_slice().into(),
            main: [1; 32],
            from: [1; 32],
            combine: Combine::Squash,
            train_upstream: Some([3; 32]),
            members: Box::new([PrepareMember {
                number: 12,
                branch: b"temper/7/c12".as_slice().into(),
                prefix: b"temper/7/l13".as_slice().into(),
                head: [2; 32],
                message: b"Merge \"title\"\n\nLanded".as_slice().into(),
                squash: b"title\n\nTemper-Change: 12".as_slice().into(),
                combine: Combine::Squash,
                head_trailers,
            }]),
        }
    }

    #[test]
    fn a_prepare_spec_is_the_empty_command_and_exact_request() {
        let request = request(false);
        let bytes = spec(&request, 16_384).expect("bounded prepare");
        let decoded = v1::JobSpec::decode(&v1::CEILINGS, &mut skein_lib::Reader::new(&bytes)).expect("encoded spec");
        assert_eq!(decoded.command.as_ref(), b"");
        assert!(!decoded.refusal);
        assert_eq!(decoded.request.as_ref(), br#"{"version":1,"repository":"repo","main":"0101010101010101010101010101010101010101010101010101010101010101","from":"0101010101010101010101010101010101010101010101010101010101010101","combine":"squash","train_upstream":"0303030303030303030303030303030303030303030303030303030303030303","hooks":true,"members":[{"number":12,"branch":"temper/7/c12","prefix":"temper/7/l13","head":"0202020202020202020202020202020202020202020202020202020202020202","message":"Merge \"title\"\n\nLanded","squash":"title\n\nTemper-Change: 12"}],"upstreams":[],"gates":[]}"#);
        assert!(spec(&request, u32::try_from(bytes.len()).expect("length") - 1).is_none());
        let mut no_upstream = request;
        no_upstream.train_upstream = None;
        let bytes = spec(&no_upstream, 16_384).expect("bounded prepare without an upstream");
        let decoded = v1::JobSpec::decode(&v1::CEILINGS, &mut skein_lib::Reader::new(&bytes)).expect("encoded spec");
        let middle = br#""combine":"squash","hooks":true,"members":["#;
        assert!(skein_lib::bytes::find(&decoded.request, middle).is_some());
    }

    #[test]
    fn a_flagged_prepare_member_encodes_head_trailers_after_squash() {
        let bytes = spec(&request(true), 16_384).expect("bounded prepare");
        let decoded = v1::JobSpec::decode(&v1::CEILINGS, &mut skein_lib::Reader::new(&bytes)).expect("encoded spec");
        let member_end = br#""squash":"title\n\nTemper-Change: 12","head_trailers":true}]"#;
        assert!(skein_lib::bytes::find(&decoded.request, member_end).is_some());
    }

    #[test]
    fn conflicts_array_presence_and_each_entries_files_are_read_as_json() {
        let result = br#"{"combined":[{"member":1,"by":"merge"}],"conflicts":[{"member":2,"with":"branch","files":["code","docs/a,b"],"cut":false},{"member":4,"with":"member","files":["quoted\"name","line\nname"],"cut":true}]}"#;
        assert_eq!(
            conflict_files(result).expect("conflict files").as_ref(),
            b"code, docs/a,b, quoted\"name, line\nname"
        );
        assert_eq!(conflict_files(br#"{"conflicts":[]}"#).expect("present array").as_ref(), b"");
        assert_eq!(conflict_files(br#"{"combined":[{"member":1,"by":"merge"}]}"#), None);
        assert_eq!(conflict_files(br#"{"message":"\"conflicts\""}"#), None);
        assert_eq!(conflict_files(br#"{"conflicts":{"files":["code"]}}"#), None);
        assert_eq!(conflict_files(br#"{"conflicts":[{"files":"code"}]}"#), None);
        assert_eq!(conflict_files(br#"{"conflicts":[{"files":[7]}]}"#), None);
        assert_eq!(conflict_files(br#"{"conflict":{"files":["code"]}}"#), None);
        assert_eq!(conflict_files(b"{not JSON}"), None);
    }
}
