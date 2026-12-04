//! Independent whole-commit prefixes (protocol/store/testing.md, 1).
use jig_domain_core as core;
use jig_domain_core_vocabulary::{OutputBegin, OutputEnd, OutputPart, OutputRecord};
use jig_protocol_store::{OutputProcess, Write};
use std::collections::BTreeMap;

#[derive(Clone, Default, Debug, PartialEq, Eq)]
pub struct State {
    pub rows: BTreeMap<core::Key, core::Record>,
    pub application: BTreeMap<Box<[u8]>, Box<[u8]>>,
    pub turns: BTreeMap<u64, Vec<core::TurnRecord>>,
    pub output: BTreeMap<u64, TaskOutput>,
}

#[derive(Clone, Default, Debug, PartialEq, Eq)]
pub struct TaskOutput {
    pub gone: bool,
    pub processes: BTreeMap<(u64, u32), Process>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Process {
    begin: OutputBegin,
    length: u64,
    gaps: u64,
    end: Option<OutputEnd>,
    pub records: Vec<OutputRecord>,
}

impl Process {
    #[must_use]
    pub fn place(&self, (attempt, process): (u64, u32)) -> OutputProcess {
        OutputProcess {
            attempt,
            process,
            label: std::str::from_utf8(&self.begin.label).expect("output label").into(),
            started: self.begin.started.as_nanos() / 1_000_000,
            length: self.length,
            gaps: self.gaps,
            end: self.end.clone(),
        }
    }
}

impl TaskOutput {
    fn append(&mut self, record: &OutputRecord) {
        let key = (record.attempt, record.process);
        if let OutputPart::Begin(begin) = &record.part {
            let process = Process { begin: begin.clone(), length: 0, gaps: 0, end: None, records: Vec::new() };
            assert!(self.processes.insert(key, process).is_none());
        }
        let process = self.processes.get_mut(&key).expect("a process begins before it writes");
        match &record.part {
            OutputPart::Begin(_) => {}
            OutputPart::Chunk(chunk) => process.length += u64::try_from(chunk.bytes.len()).expect("chunk size"),
            OutputPart::Gap(gap) => {
                process.length += gap.bytes;
                process.gaps += gap.bytes;
            }
            OutputPart::End(end) => process.end = Some(end.clone()),
        }
        process.records.push(record.clone());
        self.gone = false;
    }
}

#[derive(Debug)]
pub struct Model {
    pub acknowledged: u64,
    pub prefixes: BTreeMap<u64, State>,
}

impl Default for Model {
    fn default() -> Self {
        Self { acknowledged: 0, prefixes: BTreeMap::from([(0, State::default())]) }
    }
}

impl Model {
    pub fn stage(&mut self, number: u64, writes: &[Write]) {
        assert!(number > self.acknowledged, "submission follows the acknowledged prefix");
        let mut state = self.prefixes.get(&(number - 1)).expect("preceding submitted prefix").clone();
        // A restarted root can reuse the number of an uncertain commit.
        self.prefixes.retain(|staged, _| *staged < number);
        for write in writes {
            match write {
                Write::Wires | Write::Opening(_) => {}
                Write::DropHistory { task } => {
                    if let Some(output) = state.output.get_mut(task) {
                        output.processes.clear();
                    }
                }
                Write::Output { task, record } => state.output.entry(*task).or_default().append(record),
                Write::Save(core::Record::Core(core::CoreRecord::Turn(turn))) => {
                    state.turns.entry(turn.task).or_default().push(turn.clone());
                }
                Write::Copy { from, to } => {
                    let core::Record::Core(core::CoreRecord::Settings(core::settings::Record::Revision {
                        revision,
                        ..
                    })) = state.rows.get(from).expect("held revision").clone()
                    else {
                        panic!("revision row")
                    };
                    let row = core::Record::Core(core::CoreRecord::Settings(core::settings::Record::Revision {
                        history: true,
                        revision,
                    }));
                    state.rows.insert(to.clone(), row);
                }
                Write::Save(row) => {
                    state.rows.insert(row.key(), row.clone());
                }
                Write::Erase(key) => {
                    state.rows.remove(key);
                }
                Write::DropTranscript { task } => {
                    state.turns.remove(task);
                    if let Some(output) = state.output.get_mut(task) {
                        output.gone = true;
                        for process in output.processes.values_mut() {
                            process.records.clear();
                        }
                    }
                }
                Write::Put { key, value } => {
                    state.application.insert(key.clone(), value.clone());
                }
                Write::Remove { key } => {
                    state.application.remove(key);
                }
            }
        }
        self.prefixes.insert(number, state);
    }

    pub fn acknowledge(&mut self, number: u64) {
        assert_eq!(number, self.acknowledged + 1);
        self.acknowledged = number;
    }

    /// An upgrading open's commits are the store's own (protocol/store/opening.md 2): the
    /// acknowledged prefix moves to its last as the root wrote it, and the
    /// fixtures' model, not this one, checks the records' bytes.
    pub fn upgraded(&mut self, last: u64) {
        let state = self.prefixes.get(&self.acknowledged).expect("acknowledged prefix").clone();
        self.prefixes.insert(last, state);
        self.acknowledged = last;
    }

    pub fn recovered(&mut self, last: u64) {
        assert!(self.prefixes.contains_key(&last), "recovered a model prefix");
        self.acknowledged = last;
        self.prefixes.retain(|number, _| *number <= last);
    }
}
