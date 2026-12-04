//! Atomic output appends and their as-yet undurable places (jig/docs/design/protocol/store/output.md, 3).
use super::{place_key, stored};
use crate::{CommitCheck, Store, codec::component::OutputPlace, logs, view};
use jig_domain_core_vocabulary::{OutputPart, OutputRecord};
use skein_kv::Op;
use skein_lib::{List, Map};

type Process = (u64, u64, u32);

#[derive(Debug)]
pub(crate) struct State {
    ends: Map<u64, (u64, u64)>,
    places: Map<Process, (u64, OutputPlace)>,
}
impl State {
    pub(crate) fn new(capacity: u32) -> Self {
        Self { ends: Map::with_capacity(capacity), places: Map::with_capacity(capacity) }
    }

    pub(crate) fn has_places(&self, task: u64) -> bool {
        self.places.range((task, 0, 0)..=(task, u64::MAX, u32::MAX)).next().is_some()
    }

    pub(crate) fn committed(&mut self, number: u64) {
        let mut tasks = List::with_capacity(self.ends.len());
        for (task, (through, _)) in &self.ends {
            if *through <= number {
                tasks.push(*task).expect("bounded reservations");
            }
        }
        for task in tasks.into_boxed() {
            let _: Option<(u64, u64)> = self.ends.remove(&task);
        }
        let mut processes = List::with_capacity(self.places.len());
        for (process, (through, _)) in &self.places {
            if *through <= number {
                processes.push(*process).expect("bounded reservations");
            }
        }
        for process in processes.into_boxed() {
            let _retired = self.places.remove(&process);
        }
    }
}

pub(crate) struct Batch {
    // None is a drop, which cannot share its log with an append in this commit.
    ends: Map<u64, Option<u64>>,
    places: Map<Process, OutputPlace>,
}
impl Batch {
    pub(crate) fn new(writes: u32) -> Self {
        Self { ends: Map::with_capacity(writes), places: Map::with_capacity(writes) }
    }

    pub(crate) fn drop_log(&mut self, task: u64) -> Result<(), CommitCheck> {
        if let Some(Some(_)) = self.ends.get(&task) {
            return Err(CommitCheck::Capacity);
        }
        let _: Option<Option<u64>> = self.ends.insert(task, None).or(Err(CommitCheck::Capacity))?;
        Ok(())
    }

    pub(crate) fn append(&mut self, store: &mut Store, task: u64, record: OutputRecord) -> Result<Op, CommitCheck> {
        if store.rehearsal.is_some() || crate::upgrade::switch::pending(store) {
            return Err(CommitCheck::Switching);
        }
        let log = logs::output(task).ok_or(CommitCheck::Capacity)?;
        let at = match self.ends.get(&task) {
            Some(None) => return Err(CommitCheck::Capacity),
            Some(Some(end)) => *end,
            None => match store.transcripts.output.ends.get(&task) {
                Some((_, end)) => *end,
                None => store.stores.store.log_end(log),
            },
        };
        let process = (task, record.attempt, record.process);
        let previous = match self.places.remove(&process) {
            Some(place) => Some(place),
            None => previous(store, task, record.attempt, record.process)?,
        };
        // Validate order before encoding, then stamp the frame's span onto the place.
        let mut place = moved(previous, &record, at)?;
        let bytes = stored(store, &record).ok_or(CommitCheck::Encoding)?;
        let frame = store.stores.store.frame(&bytes).or(Err(CommitCheck::Encoding))?;
        let end = at.checked_add(frame.len()).ok_or(CommitCheck::Capacity)?;
        place.end = end;
        let _previous = self.places.insert(process, place).or(Err(CommitCheck::Capacity))?;
        let _: Option<Option<u64>> = self.ends.insert(task, Some(end)).or(Err(CommitCheck::Capacity))?;
        Ok(Op::Append { log, frame })
    }

    pub(crate) fn puts(&self, store: &Store, ops: &mut List<Op>) -> Result<(), CommitCheck> {
        for ((task, attempt, process), place) in &self.places {
            let key = place_key(store, *task, *attempt, *process).ok_or(CommitCheck::Encoding)?;
            let value = place.encode().or(Err(CommitCheck::Encoding))?;
            ops.push(Op::Put { key, value }).or(Err(CommitCheck::Capacity))?;
        }
        Ok(())
    }

    pub(crate) fn reserve(mut self, state: &mut State, number: u64) -> Result<(), CommitCheck> {
        for (task, end) in &self.ends {
            let _: Option<(u64, u64)> =
                state.ends.insert(*task, (number, end.unwrap_or(0))).or(Err(CommitCheck::Capacity))?;
        }
        for _ in 0..self.places.len() {
            let (process, _) = self.places.first().expect("one place per iteration");
            let process = *process;
            let place = self.places.remove(&process).expect("first place exists");
            let _previous = state.places.insert(process, (number, place)).or(Err(CommitCheck::Capacity))?;
        }
        Ok(())
    }
}

fn previous(store: &mut Store, task: u64, attempt: u64, process: u32) -> Result<Option<OutputPlace>, CommitCheck> {
    if let Some((_, place)) = store.transcripts.output.places.get(&(task, attempt, process)) {
        return Ok(Some(place.clone()));
    }
    let key = place_key(store, task, attempt, process).ok_or(CommitCheck::Encoding)?;
    let Some(value) = view::raw_get(store, key).or(Err(CommitCheck::Reads))? else { return Ok(None) };
    Ok(Some(OutputPlace::decode(&value).or(Err(CommitCheck::Reads))?))
}

fn moved(place: Option<OutputPlace>, record: &OutputRecord, first: u64) -> Result<OutputPlace, CommitCheck> {
    match &record.part {
        OutputPart::Begin(begin) => {
            if place.is_some() || record.at != 0 {
                return Err(CommitCheck::Output);
            }
            Ok(OutputPlace {
                first,
                end: first,
                length: 0,
                gaps: 0,
                label: begin.label.clone(),
                started: begin.started.as_nanos().div_euclid(1_000_000),
                ended: None,
            })
        }
        OutputPart::Chunk(chunk) => {
            let mut place = continuing(place, record.at)?;
            let mut length = 0_u64;
            for run in &chunk.runs {
                if run.length == 0 {
                    return Err(CommitCheck::Output);
                }
                length = length.checked_add(u64::from(run.length)).ok_or(CommitCheck::Output)?;
            }
            if length == 0 || length != skein_lib::len_u64(chunk.bytes.len()) {
                return Err(CommitCheck::Output);
            }
            place.length = place.length.checked_add(length).ok_or(CommitCheck::Output)?;
            Ok(place)
        }
        OutputPart::Gap(gap) => {
            let mut place = continuing(place, record.at)?;
            if gap.bytes == 0 {
                return Err(CommitCheck::Output);
            }
            place.length = place.length.checked_add(gap.bytes).ok_or(CommitCheck::Output)?;
            place.gaps = place.gaps.checked_add(gap.bytes).ok_or(CommitCheck::Output)?;
            Ok(place)
        }
        OutputPart::End(end) => {
            let mut place = continuing(place, record.at)?;
            place.ended = Some(end.clone());
            Ok(place)
        }
    }
}

fn continuing(place: Option<OutputPlace>, at: u64) -> Result<OutputPlace, CommitCheck> {
    let place = place.ok_or(CommitCheck::Output)?;
    if place.ended.is_some() || place.length != at {
        return Err(CommitCheck::Output);
    }
    Ok(place)
}
