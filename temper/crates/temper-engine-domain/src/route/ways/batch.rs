//! Draw a pending batch over the last good tree (temper/docs/design/domain/forge/temper-dir.md, 4.1).
use super::{Decision, Domain, Env, Limits, forge, inputs, page_reads, project_ways};
use crate::{WaysBatchAnswer, WaysBatchRead, ways};
use alloc::boxed::Box;
use jig_domain_core::documents::Frame;
use skein_lib::{List, Map, ReplyTo, bytes};
use temper_protocol_temper_dir as method;
use temper_protocol_ways::{batch_ways_toml, judgement::way_path, stock_ways_toml};
use ways::work::offers::{self, WAYS_TOML};

const FAULTS: u32 = 16;
const FAULT_BYTES: usize = 1024;

pub(in crate::route) fn read(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    reply: ReplyTo,
    frame: &Frame,
    batch: WaysBatchRead,
) {
    let delivery = match answer(domain, env, decision, frame, batch) {
        Some(answer) => {
            crate::Delivery::ForgeRead { reply, answer: crate::ForgeReadAnswer::WaysBatch(Box::new(answer)) }
        }
        None => crate::Delivery::Read {
            reply,
            answer: jig_domain_core::reads::Answer::None(jig_domain_core::reads::Why::Unknown),
        },
    };
    super::super::emit(decision, &env.limits, delivery);
}

fn answer(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    frame: &Frame,
    batch: WaysBatchRead,
) -> Option<WaysBatchAnswer> {
    let project = batch.project;
    let Some(home) = domain.forge.home(project) else {
        return Some(refused(b".temper/: this project has no home repository"));
    };
    let provider = home.provider;
    let Some(last) = domain.forge.temper_revision(project) else {
        return Some(refused(b".temper/: the home's tree isn't read yet"));
    };
    if last.home != provider || last.number == 0 || last.commit.is_none() {
        return Some(refused(b".temper/: the home's tree isn't read yet"));
    }
    let composed = compose(last, batch);
    let facts = page_reads::project(domain, env, decision, frame.party, project)?;
    let inputs = inputs(domain, project, &facts, frame.kind, &[], None, None);
    Some(draw(&domain.forge, composed, &inputs))
}

fn refused(words: &[u8]) -> WaysBatchAnswer {
    WaysBatchAnswer { ways: Box::default(), faults: Box::new([words.into()]), past: 0, exits: Box::default() }
}

struct Composed {
    revision: forge::DotTemperRevision,
    offer: Box<[Box<[u8]>]>,
    stock: bool,
    outside: Box<[Box<[u8]>]>,
}

fn compose(last: &forge::DotTemperRevision, batch: WaysBatchRead) -> Composed {
    let WaysBatchRead { project: _, offer, default, files } = batch;
    let mut defaults = List::uncapped();
    for row in &default {
        defaults.push((row.command, row.way.as_ref())).expect("one entry per submitted default");
    }
    let old = offers::file(last, WAYS_TOML);
    let old_text = if let Some(file) = old { file.bytes.as_ref() } else { b"" };
    let text = batch_ways_toml(old_text, &offer, defaults.as_slice());
    let mut overlay = Map::uncapped();
    let mut outside = List::uncapped();
    for file in files {
        if batch_file(&file.path) {
            let _earlier = overlay.insert(file.path, file.bytes).expect("bounded batch files");
        } else {
            outside.push(file.path).expect("one fault per submitted file");
        }
    }
    let _earlier = overlay.insert(WAYS_TOML.into(), text).expect("composed catalogue");
    for file in &last.files {
        if !overlay.contains_key(file.path.as_ref()) {
            let _earlier = overlay.insert(file.path.clone(), file.bytes.clone()).expect("bounded retained files");
        }
    }
    let mut files = List::with_capacity(overlay.len());
    for _ in 0..overlay.len() {
        let path = overlay.first().expect("one step per file").0.clone();
        let bytes = overlay.remove(path.as_ref()).expect("the first file");
        files.push(forge::DotTemperFile { path, bytes }).expect("one file per path");
    }
    let revision = forge::DotTemperRevision {
        project: last.project,
        number: last.number,
        home: last.home,
        commit: last.commit,
        method: true,
        files: files.into_boxed(),
        observed: last.observed,
        refused: None,
    };
    Composed { revision, offer, stock: old.is_none(), outside: outside.into_boxed() }
}

fn batch_file(path: &[u8]) -> bool {
    for (directory, extension) in [(b".temper/ways/".as_slice(), b".toml".as_slice()), (b".temper/charters/", b".md")] {
        if let Some(tail) = path.strip_prefix(directory)
            && let Some(name) = tail.strip_suffix(extension)
        {
            return !name.is_empty() && !name.contains(&b'/');
        }
    }
    false
}

fn draw(forge: &forge::Domain, composed: Composed, inputs: &ways::Inputs) -> WaysBatchAnswer {
    let Composed { revision, offer, stock, outside } = composed;
    let deployment = forge.deployment_charters();
    let (verdict, omitted) = forge.judge_temper_revision_with_omissions(&revision);
    let catalogue = offers::file(&revision, WAYS_TOML).expect("composed catalogue");
    let defaults = method::read_ways_toml(&catalogue.bytes).ok();
    let stock_defaults = if stock { Some(stock_ways_toml()) } else { None };
    let files = forge::revision_files(&revision);
    let charters = forge::project_charters(files.as_slice());
    let mut ways = List::uncapped();
    let mut readable = List::uncapped();
    let mut by_path = Map::<Box<[u8]>, List<Box<[u8]>>>::uncapped();
    let mut faults = List::with_capacity(FAULTS);
    let mut room = FAULTS.saturating_sub(u32::try_from(verdict.faults.len()).expect("bounded judgement"));
    for fault in verdict.faults {
        let text = fault_text(&fault);
        if !offered_file(&offer, &fault.path) {
            faults.push(text).expect("bounded judgement");
            continue;
        }
        if !by_path.contains_key(fault.path.as_ref()) {
            let _earlier = by_path.insert(fault.path.clone(), List::uncapped()).expect("bounded fault paths");
        }
        by_path.get_mut(fault.path.as_ref()).expect("fault path retained").push(text).expect("bounded faults");
    }
    for name in &offer {
        let path = way_path(name);
        let row_faults =
            if let Some(found) = by_path.get(path.as_ref()) { found.clone().into_boxed() } else { Box::default() };
        let mut row = ways::WayRow {
            name: name.clone(),
            headline: Box::default(),
            line: None,
            exit: None,
            takes: Box::default(),
            path: None,
            faults: Box::default(),
        };
        if let Some((way, stock)) = read_way(&revision, path.as_ref(), name, stock) {
            if let Some(defaults) = &defaults
                && row_faults.is_empty()
                && !omitted.contains(path.as_ref())
            {
                let (defaults, charters) = if stock {
                    (stock_defaults.as_ref().expect("stock fallback"), [].as_slice())
                } else {
                    (defaults, charters.as_ref())
                };
                row = project_ways::way_row(&way, defaults, deployment.reviewer.as_ref(), charters, inputs);
            } else {
                row.headline.clone_from(&way.headline);
                row.line.clone_from(&way.line);
                if let Some(kind) = method::exit_kind(&way) {
                    row.exit = Some(offers::exit_kind_view(kind));
                }
                row.takes = offers::exit_takes_view(&way.takes);
            }
            readable.push(way).expect("one file per offered name");
        }
        row.faults = row_faults;
        ways.push(row).expect("one row per offered name");
    }
    let mut past = verdict.more;
    for path in outside {
        if room == 0 {
            past = past.saturating_add(1);
        } else {
            faults
                .push(bytes::concat(&[&path, b": a batch holds ways' and charters' files alone"]))
                .expect("checked batch fault room");
            room = room.saturating_sub(1);
        }
    }
    WaysBatchAnswer {
        ways: ways.into_boxed(),
        faults: faults.into_boxed(),
        past,
        exits: offers::exit_views_from(method::exits(readable.as_slice())),
    }
}

fn offered_file(offer: &[Box<[u8]>], path: &[u8]) -> bool {
    if let Some(tail) = path.strip_prefix(b".temper/ways/")
        && let Some(name) = tail.strip_suffix(b".toml")
    {
        for offered in offer {
            if offered.as_ref() == name {
                return true;
            }
        }
    }
    false
}

fn read_way(revision: &forge::DotTemperRevision, path: &[u8], name: &[u8], stock: bool) -> Option<(method::Way, bool)> {
    if let Some(file) = offers::file(revision, path) {
        return Some((method::read_way(name, &file.bytes).ok()?, false));
    }
    if stock {
        // Stock is a preview fallback, not an implicit addition to the tree being judged.
        for way in method::stock_ways() {
            if way.name == name {
                return Some((method::read_way(name, way.text).expect("stock ways read"), true));
            }
        }
    }
    None
}

fn fault_text(fault: &method::Fault) -> Box<[u8]> {
    let words =
        if fault.line == 0 { bytes::concat(&[&fault.path, b": ", &fault.why]) } else { offers::fault_words(fault) };
    let text = bytes::utf8_replaced(&words);
    bytes::copy_of(bytes::utf8_prefix(&text, FAULT_BYTES))
}
