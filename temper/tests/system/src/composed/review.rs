//! Review failure walks across Smith, the worker and the change procedure.
//! Contract: temper/docs/design/domain/forge/change/gates.md, 1.
use super::{Script, VecDeque, World, agreement, call, engine, tasks};
use std::fmt::Write;
use temper_engine_domain_forge as forge;
use temper_engine_domain_forge_change as change;

fn config(seed: u64) -> engine::Config {
    let mut config = agreement::config(seed);
    config.kinds_stock = engine::landing_stock(&[rule()], &skein_lib::Map::with_capacity(0), 2, 4);
    config
}

/// The stock exact-head review, up-to-date and CI rule used in review walks.
#[must_use]
pub fn rule() -> engine::LandingRule {
    engine::LandingRule {
        sets: Box::new([]),
        connector: 0,
        kind: 4,
        enforce: true,
        ci: true,
        up_to_date: true,
        pull_request: true,
        pattern: jig_domain_authority::Pattern {
            segments: Box::new([b"forge".as_slice().into()]),
            last: jig_domain_authority::Last::Open(Box::default()),
        },
        gates: Box::new([engine::Gate { number: 1, blocking: true, freshness: engine::Freshness::Exact }]),
        approvals: Box::default(),
    }
}

impl World {
    /// Make a CI-checked change with a required review under the stock charters.
    #[must_use]
    pub fn review_change(seed: u64, reviews: Vec<Script>) -> Self {
        let producer = Script {
            pace: None,
            cue: b"Run only what your change needs".as_slice().into(),
            turns: Box::new([
                call(b"write", br#"{"path":"export.csv","content":"fruit,count\n"}"#),
                call(b"finish", br#"{"title":"Add CSV export","body":"Add the header."}"#),
            ]),
        };
        let mut world = Self::configured_with(seed, producer.clone(), true, config);
        world.work_start.entry =
            Some(super::work_start::work(b"change", b"Add export.csv containing fruit,count and a newline", 500));
        world.scripts = VecDeque::from(reviews);
        world.scripts.push_front(producer);
        world
    }

    /// Produce a pull with `bytes` changed content bytes and review it through
    /// the production assignment and receiving-worker fitting entrances.
    #[must_use]
    pub fn large_review_change(seed: u64, bytes: usize, review: Script) -> Self {
        let mut small = Self::review_change(seed, vec![review.clone(), review]);
        let producer = small.scripts.front().expect("producer script").clone();
        let mut world = Self::configured_limits(seed, producer, true, config, |limits| {
            limits.brief.read_bytes = 131_072;
            limits.brief.brief_bytes = 131_072;
            limits.brief.budgets.pull = 131_072;
            limits.forge.brief_bytes = 131_072;
            limits.journal.result_bytes = 131_072;
        });
        world.work_start.entry = small.work_start.entry.take();
        world.scripts = std::mem::take(&mut small.scripts);
        let producer = world.scripts.front_mut().expect("producer script");
        let mut turns = vec![call(b"read", br#"{"path":"export.csv","offset":1,"window":128}"#)];
        turns.extend(producer.turns.clone());
        producer.turns = turns.into_boxed_slice();
        world.forge.advance(b"org/repo", b"main", b"export.csv", &vec![b'x'; bytes - b"fruit,count\n".len()]);
        world
    }

    /// The fitted charter delivered to the reviewer at the process entrance.
    #[must_use]
    pub fn review_charter(&self, task: u64) -> smith_domain_run::Charter {
        let process = if self.assignment().task == task {
            &self.lanes[0].process
        } else {
            self.parked.get(&task).expect("review process")
        };
        smith_protocol_channel::decode_charter(
            &process.charter,
            &smith_charter::CEILINGS,
            &super::worker_protocol::endpoints_with_dialect(3),
        )
        .expect("receiving charter")
    }

    /// Count the changed before/after contents reported by the fake forge.
    pub fn pull_diff_bytes(&mut self) -> usize {
        let number = self.reviewed_change().pull.expect("pull opened");
        let answer = self
            .forge
            .api(b"org/repo", 1, super::fake::Op::Read(super::fake::Read::PullFiles { number, page: 1, limit: 100 }))
            .expect("pull files");
        let super::fake::Answer::PullFiles { files, more, .. } = answer else { panic!("pull files answer") };
        assert!(!more);
        files
            .iter()
            .map(|file| {
                file.before.as_ref().map_or(0, |text| text.len()) + file.after.as_ref().map_or(0, |text| text.len())
            })
            .sum()
    }

    /// The durable change being judged, including CI and gate failure accounting.
    #[must_use]
    pub fn reviewed_change(&self) -> forge::ChangeRow {
        let task = self.store.rows.values().find_map(change_row).expect("change created").task;
        self.store.change(task).expect("durable change parts")
    }

    /// The real Smith run kept for a review, including its reads and terminal failure.
    #[must_use]
    pub fn review_agent(&self, task: u64) -> &super::Agent {
        if self.assignment().task == task {
            self.agent()
        } else {
            self.parked.get(&task).expect("completed review").agent()
        }
    }

    /// Identify the current review child and its own-branch head, not just its charter.
    #[must_use]
    pub fn review_gate(&self, number: u64) -> [u8; 32] {
        let row = self.reviewed_change();
        let head = row.change.last_head.expect("review head");
        assert_eq!(row.delegate, Some((self.assignment().task, change::Delegate::Gate { number, head })));
        assert!(matches!(self.assignment().run.contract, tasks::Contract::Verdict { .. }));
        head
    }

    /// Verify the fake CI passed at the head before the reviewer starts.
    pub fn assert_review_ci(&mut self) {
        let number = self.reviewed_change().pull.expect("pull opened before review");
        let head = self.reviewed_change().change.last_head.expect("review head");
        let answer = self
            .forge
            .api(
                &self.repository_name,
                self.forge_binding.user,
                super::fake::Op::Read(super::fake::Read::Pull { number }),
            )
            .expect("pull read");
        let super::fake::Answer::Pull(pull) = answer else { panic!("pull answer") };
        assert_eq!(skein_fake_forge_domain::object_bytes(pull.commit).as_slice(), &head[..20]);
        assert!(!pull.statuses.is_empty());
        assert!(pull.statuses.iter().all(|status| status.state == super::fake::Check::Passed));
    }

    pub(super) fn bind_review_script(&mut self) {
        let Some(script) = self.scripts.front_mut() else { return };
        // Only the script's explicit placeholder is supplied by this world.
        let head = self.store.rows.values().find_map(change_row).and_then(|row| row.change.last_head);
        let Some(head) = head else { return };
        let mut hex = String::new();
        for byte in &head[..20] {
            write!(&mut hex, "{byte:02x}").expect("writing a string");
        }
        for turn in &mut script.turns {
            for line in &mut turn.lines {
                if let skein_fake_llm_domain::api::Line::Call { arguments, .. } = line {
                    *arguments = String::from_utf8(arguments.to_vec())
                        .expect("script JSON")
                        .replace("$HEAD", &hex)
                        .into_bytes()
                        .into_boxed_slice();
                }
            }
        }
    }

    /// Drive to a review assignment, or a terminal change hold/landing.
    pub fn until_review_or_terminal(&mut self, after: u64) {
        for _ in 0..10000 {
            self.wait_tick();
            if self.lanes[0].assignment.as_ref().is_some_and(|assignment| {
                assignment.task > after && matches!(assignment.run.contract, tasks::Contract::Verdict { .. })
            }) {
                return;
            }
            if self.store.rows.values().any(|row| {
                matches!(row,
                engine::Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(row)))
                    if row.number == after && matches!(row.run().expect("hosted fixture").retry_notice, Some(tasks::RetryNotice::Failed { .. })))
            }) {
                return;
            }
            if self
                .store
                .rows
                .values()
                .filter_map(change_row)
                .any(|row| matches!(row.change.state, change::State::Held { .. } | change::State::Landed { .. }))
            {
                return;
            }
        }
        panic!("review did not advance: {:?}; change {:?}", self.observed, self.reviewed_change());
    }
}

pub(super) fn decode(name_bytes: &[u8], tool: &[u8], bytes: &[u8]) -> engine::CallInput {
    // The world's protocol face refuses malformed reads, as the service does.
    let name = smith_domain_run::CallName { activation: 1, completion: 1, position: 1 };
    let input = smith_domain_run::HostInput::attested(bytes.into()).expect("bounded script input");
    match temper_engine_smith::call(name, tool, &input) {
        Ok(temper_engine_smith::Decoded::Call(_)) => {
            engine::CallInput::Tool(super::link::decode(name_bytes, tool, bytes))
        }
        Ok(temper_engine_smith::Decoded::Answered(answer)) => {
            let (body, error) = answer.into_parts();
            engine::CallInput::Answered(jig_domain_core::SettledAnswer::Host { error, body })
        }
        Err(temper_engine_smith::Problem::Range(member)) => {
            engine::CallInput::Answered(jig_domain_core::SettledAnswer::Host {
                error: true,
                body: format!("host call out of range: {}", String::from_utf8_lossy(member)).into_bytes().into(),
            })
        }
        Err(other) => panic!("unscripted decode refusal: {other:?}, tool {tool:?}, input {bytes:?}"),
    }
}

fn change_row(record: &engine::Record) -> Option<&forge::ChangeHot> {
    if let engine::Record::Forge { row } = record
        && let forge::Stored::ChangeHot(row) = row.as_ref()
    {
        return Some(row);
    }
    None
}
