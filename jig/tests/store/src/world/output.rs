//! Observe output through the component's paging protocol (protocol/store/output.md, 4 and 8).
use super::{OWNER, World, root};
use jig_domain_core_vocabulary::OutputRecord;
use jig_protocol_store::{Event, OutputAnswer, OutputProcess, OutputRead, Request, Write, codec, keys, logs};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, PartialEq, Eq)]
pub enum OutputPages {
    Records(Vec<OutputRecord>),
    Gone,
    Missing,
}

#[derive(Debug, PartialEq, Eq)]
pub struct ReadOutput {
    pub places: Vec<OutputProcess>,
    pub gone: bool,
    pub pages: BTreeMap<(u64, u32), [OutputPages; 2]>,
}

impl World {
    /// A task's attempt is durable before its first output batch.
    #[must_use]
    pub fn output_world(seed: u64, sets: jig_protocol_store::OwnerSets, linked: bool) -> Self {
        let mut world = Self::unopened(seed);
        world.owner_sets(sets);
        assert_eq!(world.open(), Some(0));
        let mut first = root::first().into_vec();
        if linked {
            first.push(Write::Save(root::person(1)));
        }
        assert_eq!(world.commit(first.into_boxed_slice()), Some(1));
        assert_eq!(world.commit(Box::new([Write::Save(root::header(2)), root::attempt(root::LIVE, 2)])), Some(2));
        world
    }

    /// Lay a valid kv frame around malformed output after the component has stopped.
    pub fn seed_bad_output_record(&mut self, number: u64, body: &[u8]) {
        let map = self.env.limits.store;
        let frame = skein_kv::Store::memory(&map).frame(body).expect("bounded malformed record");
        let header = root::header(number);
        let key = keys::encode(&header.key(), map.key).expect("header key");
        let limits = codec::limits(&self.env.limits.core).expect("world codec limits");
        let value = codec::encode(&header, &limits, &[]).expect("header value");
        let log = logs::output(root::LIVE).expect("output log number");
        self.seed_store_map(
            Box::new([skein_kv::Op::Append { log, frame }, skein_kv::Op::Put { key, value }]),
            Some(skein_kv::LogRule { prefix: Box::from(logs::EXTENTS) }),
        );
    }

    // Probe processes even when their places do not survive, including a begin
    // in the uncertain commit or a process whose log retention dropped.
    pub(super) fn output_probes(&self) -> BTreeMap<u64, BTreeSet<(u64, u32)>> {
        let mut probes: BTreeMap<u64, BTreeSet<_>> = BTreeMap::new();
        for prefix in self.model.prefixes.values() {
            for (&task, output) in &prefix.output {
                probes.entry(task).or_default().extend(output.processes.keys().copied());
            }
        }
        probes
    }

    pub fn read_output(&mut self, task: u64, mut probes: BTreeSet<(u64, u32)>) -> ReadOutput {
        let mut places = Vec::new();
        let mut after = None;
        let mut was_gone = None;
        let gone = loop {
            let OutputAnswer::Processes { processes, next, gone } = self.output(OutputRead::Processes { task, after })
            else {
                panic!("expected a list of output processes for task {task}");
            };
            if let Some(was_gone) = was_gone {
                assert_eq!(gone, was_gone, "gone is the same on every process page");
            }
            was_gone = Some(gone);
            places.extend(processes);
            let Some(next) = next else { break gone };
            assert!(after < Some(next), "process cursor advances");
            after = Some(next);
        };
        probes.extend(places.iter().map(|place| (place.attempt, place.process)));
        let pages = probes
            .into_iter()
            .map(|(attempt, process)| {
                (
                    (attempt, process),
                    [false, true].map(|backwards| self.output_pages(task, attempt, process, backwards)),
                )
            })
            .collect();
        ReadOutput { places, gone, pages }
    }

    fn output_pages(&mut self, task: u64, attempt: u64, process: u32, backwards: bool) -> OutputPages {
        let mut collected = Vec::new();
        let mut after = None;
        loop {
            match self.output(OutputRead::Page { task, attempt, process, backwards, after }) {
                OutputAnswer::Gone if after.is_none() => return OutputPages::Gone,
                OutputAnswer::Missing if after.is_none() => return OutputPages::Missing,
                OutputAnswer::Records { records, next, .. } => {
                    collected.extend(records);
                    let Some(next) = next else { return OutputPages::Records(collected) };
                    if let Some(after) = after {
                        assert!(if backwards { next < after } else { next > after }, "record cursor advances");
                    }
                    after = Some(next);
                }
                answer => panic!("output page for {task}/{attempt}/{process}, backwards {backwards}: {answer:?}"),
            }
        }
    }

    fn output(&mut self, read: OutputRead) -> OutputAnswer {
        let mut events = self.request(Request::Output {
            owner: OWNER,
            read,
            rows: 1,
            bytes: u64::from(self.env.limits.store.page.bytes),
        });
        assert_eq!(events.len(), 1, "output terminal: {events:?}");
        let Some(Event::Output { owner: OWNER, answer }) = events.pop() else { panic!("output terminal for {read:?}") };
        answer
    }
}
