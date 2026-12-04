//! Output logs have places in the component inventory, not typed root rows.
use super::{Event, OutputAnswer, OutputRead, READER, ReadbackFinding, Request, Store, core, inventory};
use std::collections::BTreeMap;

pub(super) struct Place<'a> {
    pub key: &'a [u8],
    pub task: u64,
    pub attempt: u64,
    pub process: u32,
    pub first: u64,
    pub end: u64,
}

impl Store {
    /// A quiescent read of the component's output log or process list.
    pub fn output(&mut self, read: OutputRead) -> OutputAnswer {
        self.probe_output(read).expect("output probe has one terminal at a quiescent cut")
    }

    fn probe_output(&mut self, read: OutputRead) -> Result<OutputAnswer, ReadbackFinding> {
        let page = self.checked.limits().store.page;
        let event = self.readback_query(Request::Output {
            owner: READER,
            read,
            rows: page.rows,
            bytes: u64::from(page.bytes),
        })?;
        let Event::Output { owner: READER, answer } = event else {
            return Err(ReadbackFinding::Inventory { key: None, reason: format!("output terminal: {event:?}") });
        };
        Ok(answer)
    }
}

pub(super) fn readback(
    store: &mut Store,
    extents: &BTreeMap<u64, u64>,
    places: &[Place<'_>],
) -> Result<(), ReadbackFinding> {
    let mut ends = BTreeMap::<u64, u64>::new();
    for place in places {
        if place.first >= place.end {
            return Err(inventory(place.key, "nonempty output place"));
        }
        if let Some(extent) = extents.get(&place.task) {
            if place.end > *extent {
                return Err(inventory(place.key, "output place within its extent"));
            }
            let end = ends.entry(place.task).or_default();
            *end = (*end).max(place.end);
            let forwards = records(store, place, false)?;
            let mut backwards = records(store, place, true)?;
            backwards.reverse();
            if forwards.is_empty() || forwards != backwards {
                return Err(inventory(place.key, "complete output frame orders agree"));
            }
        } else if !matches!(store.probe_output(page(place, false, None))?, OutputAnswer::Gone) {
            return Err(inventory(place.key, "a dropped output log reads gone"));
        }
    }
    if &ends != extents {
        return Err(ReadbackFinding::Inventory { key: None, reason: "output places cover their extents".into() });
    }
    Ok(())
}

fn page(place: &Place<'_>, backwards: bool, after: Option<u64>) -> OutputRead {
    OutputRead::Page { task: place.task, attempt: place.attempt, process: place.process, backwards, after }
}

fn records(store: &mut Store, place: &Place<'_>, backwards: bool) -> Result<Vec<core::OutputRecord>, ReadbackFinding> {
    let mut after = None;
    let mut found = Vec::new();
    loop {
        let answer = store.probe_output(page(place, backwards, after))?;
        let OutputAnswer::Records { records, next, .. } = answer else {
            return Err(inventory(place.key, format!("output page: {answer:?}")));
        };
        found.extend(records);
        let Some(next) = next else { return Ok(found) };
        if after.is_some_and(|after| if backwards { next >= after } else { next <= after }) {
            return Err(inventory(place.key, "output cursor advances"));
        }
        after = Some(next);
    }
}
