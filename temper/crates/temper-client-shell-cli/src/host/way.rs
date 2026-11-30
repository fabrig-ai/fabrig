//! Copy a stock or gallery way without an engine act (temper/docs/design/client/ctl/ways.md, 3).
use super::{OneShot, Parsed, root};
use crate::directory::copy::{Copy, Destination, Kind, Target, Written};
use skein_io::{file, kernel::Error};
use skein_json::writer::{Encoder, Limits};
use temper_client_tools::{
    jig::{
        FileEnd, Printed,
        call::{Call, Value, value},
    },
    table::CHARTER_COPY_AT,
};
use temper_protocol_ways::{AgentCharter, Executor, GalleryEntry, GalleryKind, Name, gallery, read_way, stock_ways};

mod offer;

const FIRST_OFFER: &[u8] = b"The project switches to its own ways when .temper/ways.toml lands.";
const BAD_PATH: &[u8] = b"way copy: invalid destination path";

enum Check {
    Way(Copy),
    Offer(Target),
    Charter { words: CharterWords, target: Target },
}
enum CharterWords {
    Gallery(&'static [u8]),
    Deployment(Name),
}
impl Check {
    fn target(&self) -> (&Target, u32) {
        match self {
            Self::Way(file) => (&file.target, 0),
            Self::Offer(target) => (target, offer::FILE_BYTES),
            Self::Charter { target, .. } => (target, 0),
        }
    }
}

pub(super) struct WayCopy {
    name: &'static [u8],
    json: bool,
    checks: Vec<Check>,
    checking: Option<Check>,
    missing: Vec<(Name, Target)>,
    reading: Option<(Name, Target)>,
    files: Vec<Copy>,
    offer: Option<Copy>,
    first_offer: bool,
    written: Vec<Written>,
}
impl WayCopy {
    fn new(call: &Call, json: bool) -> Result<Self, Vec<u8>> {
        let Some(Value::Text(name)) = value(call, 0) else { unreachable!("way copy takes a name") };
        let (name, text, charters) = if let Some(stock) = stock_ways().iter().find(|stock| stock.name == name.as_ref())
        {
            (stock.name, stock.text, [].as_slice())
        } else {
            let entry = gallery_way(name)?;
            let (way, charters) = entry.files.split_first().expect("the built way's file comes first");
            (entry.name, way.text, charters)
        };
        let into = if let Some(Value::Text(path)) = value(call, 1) { Some(path.as_ref()) } else { None };
        let destination = Destination::new(into).ok_or_else(|| BAD_PATH.to_vec())?;
        let target = destination.target(Kind::Way, name, json).ok_or_else(|| BAD_PATH.to_vec())?;
        let copy = Copy { target, bytes: text.into(), expected: file::Expect::Absent };
        let offers = destination.target(Kind::Offer, b"", json).ok_or_else(|| BAD_PATH.to_vec())?;
        let mut checks = vec![Check::Way(copy), Check::Offer(offers)];
        let mut stock = charter_names(name, text);
        for file in charters {
            let name = file
                .path
                .strip_prefix(b".temper/charters/")
                .and_then(|leaf| leaf.strip_suffix(b".md"))
                .expect("a charter file of the way is .temper/charters/NAME.md");
            assert!(!name.contains(&b'/'), "a charter name is one path component");
            stock.retain(|candidate| candidate.as_ref() != name);
            let target = destination.target(Kind::WayCharter, name, json).ok_or_else(|| BAD_PATH.to_vec())?;
            checks.push(Check::Charter { words: CharterWords::Gallery(file.text), target });
        }
        for name in stock {
            let target = destination.target(Kind::WayCharter, &name, json).ok_or_else(|| BAD_PATH.to_vec())?;
            checks.push(Check::Charter { words: CharterWords::Deployment(name), target });
        }
        checks.reverse();
        Ok(Self {
            name,
            json,
            checks,
            checking: None,
            missing: Vec::new(),
            reading: None,
            files: Vec::new(),
            offer: None,
            first_offer: false,
            written: Vec::new(),
        })
    }

    fn checked(&mut self, event: file::Event) -> Result<(), Vec<u8>> {
        let absent = matches!(event, file::Event::Failed { error: Error::NotFound, .. });
        let regular = matches!(event, file::Event::Loaded { .. } | file::Event::TooLarge { .. });
        match self.checking.take().expect("local way copy check") {
            Check::Way(file) if absent => self.files.push(file),
            Check::Way(file) => {
                return Err(
                    if regular
                        || matches!(event, file::Event::Failed { error: Error::TooManyLinks | Error::IsADirectory, .. })
                    {
                        file.target.conflict()
                    } else {
                        file.target.failed(&event)
                    },
                );
            }
            Check::Offer(target) => {
                self.first_offer = absent;
                self.offer = offer::copy(self.name, target, event)?;
            }
            Check::Charter { words, target } if absent => match words {
                CharterWords::Gallery(text) => {
                    self.files.push(Copy { target, bytes: text.into(), expected: file::Expect::Absent });
                }
                CharterWords::Deployment(name) => self.missing.push((name, target)),
            },
            Check::Charter { .. } if regular => {}
            Check::Charter { target, .. } => return Err(target.failed(&event)),
        }
        Ok(())
    }

    fn output(&self) -> Box<[u8]> {
        if self.json {
            // Each path is at most 4095 bytes and expands by at most six bytes per input byte.
            let length = 32_768 * u32::try_from(self.written.len()).expect("number of copied files");
            let limits = Limits { depth: 4, length };
            let mut measure = Encoder::measure(&limits);
            self.encode(&mut measure);
            let mut out = Encoder::write(measure.measured().expect("bounded way copy"), &limits);
            self.encode(&mut out);
            out.finish()
        } else {
            let mut out = Vec::new();
            for file in &self.written {
                file.line(&mut out);
            }
            if self.first_offer {
                out.extend_from_slice(FIRST_OFFER);
                out.push(b'\n');
            }
            out.into_boxed_slice()
        }
    }

    fn encode(&self, out: &mut Encoder) {
        out.object_start();
        out.key(b"files");
        out.array_start();
        for file in &self.written {
            file.encode(out);
        }
        out.array_end();
        if self.first_offer {
            out.key(b"note");
            out.string(FIRST_OFFER);
        }
        out.object_end();
    }
}

impl OneShot {
    pub(super) fn prepare_way_copy(&mut self) {
        let Some(Parsed::Call { call, json }) = self.call.take() else { unreachable!("gallery way copy") };
        match WayCopy::new(&call, json) {
            Ok(way) => {
                self.way = Some(way);
                self.check_next_copy();
            }
            Err(words) => self.fail(&words),
        }
    }

    pub(super) fn prepare_way_progress(&mut self) {
        let Some(event) = self.directory.copy_checked.take() else { return };
        let way = self.way.as_mut().expect("preparing way copy");
        if let Err(words) = way.checked(event) {
            self.fail(&words);
        } else {
            self.check_next_copy();
        }
    }

    fn check_next_copy(&mut self) {
        let way = self.way.as_mut().expect("way copy");
        if let Some(check) = way.checks.pop() {
            let (target, max) = check.target();
            self.directory.check_copy(target, max);
            way.checking = Some(check);
        } else {
            self.preparing = false;
            if way.missing.is_empty() {
                self.start_way_writes();
            } else {
                way.missing.reverse();
                self.directory.start(self.class);
            }
        }
    }

    pub(super) fn way_ready(&mut self) {
        let way = self.way.as_ref().expect("way copy");
        if !way.missing.is_empty() && way.reading.is_none() {
            self.read_copy_charter();
        }
    }

    fn read_copy_charter(&mut self) {
        let way = self.way.as_mut().expect("way copy reads");
        let Some((name, target)) = way.missing.pop() else {
            self.start_way_writes();
            return;
        };
        let Parsed::Call { call, .. } = super::arguments::parse(&[b"charter", b"copy", &name])
            .expect("a recipe's charter name is a charter copy argument")
        else {
            unreachable!("charter copy")
        };
        debug_assert_eq!(call.tool, CHARTER_COPY_AT);
        way.reading = Some((name, target));
        root::step(
            &mut self.root,
            &self.root_env,
            root::Event::Call { number: 1, call, json: way.json, value: None },
            &mut self.requests,
        );
    }

    pub(super) fn way_charter_words(&mut self, printed: Printed) {
        let FileEnd::WriteNew { file } = printed.file else {
            self.print(printed);
            return;
        };
        let way = self.way.as_mut().expect("way copy reads");
        let (name, target) = way.reading.take().expect("reading a charter");
        if file.name != name {
            self.fail(&[b"way copy: the setting read returned a different charter than ", name.as_ref()].concat());
            return;
        }
        way.files.push(Copy { target, bytes: file.bytes, expected: file::Expect::Absent });
        self.read_copy_charter();
    }

    fn start_way_writes(&mut self) {
        self.until = None;
        let way = self.way.as_mut().expect("way copy ready to write");
        if let Some(offer) = way.offer.take() {
            way.files.push(offer);
        }
        way.files.reverse();
        self.write_next_copy();
    }

    pub(super) fn way_written(&mut self, written: Written) {
        self.way.as_mut().expect("writing a way").written.push(written);
        self.write_next_copy();
    }

    fn write_next_copy(&mut self) {
        let way = self.way.as_mut().expect("writing a way");
        if let Some(file) = way.files.pop() {
            self.directory.write_copy(file, way.json);
        } else {
            self.output.push(false, way.output());
            self.finish(0, false);
        }
    }
}

fn gallery_way(name: &[u8]) -> Result<&'static GalleryEntry, Vec<u8>> {
    let Some(entry) = gallery().iter().find(|entry| entry.name == name) else {
        let mut words = [b"the gallery has no way named ", name, b"; its ways: "].concat();
        let built = gallery().iter().filter(|entry| entry.kind == GalleryKind::Way && entry.needs.is_none());
        for (index, way) in built.enumerate() {
            if index > 0 {
                words.extend_from_slice(b", ");
            }
            words.extend_from_slice(way.name);
        }
        return Err(words);
    };
    if entry.kind != GalleryKind::Way {
        return Err(
            [name, b" is ", entry.kind.words(), b", not a way; temper help way-gallery shows its files"].concat()
        );
    }
    if let Some(needs) = entry.needs {
        return Err([b"way ", name, b" isn't in this build: it needs ", needs].concat());
    }
    Ok(entry)
}

#[test]
fn names_what_a_held_way_needs() {
    // `way copy pair` finds stock Pair before looking in the gallery.
    assert_eq!(
        gallery_way(b"pair").expect_err("Pair is held in the gallery"),
        b"way pair isn't in this build: it needs a pair's own copy and its Land this",
    );
}

fn charter_names(name: &[u8], text: &[u8]) -> Vec<Name> {
    let way = read_way(name, text).expect("the built-in way reads");
    let mut names = Vec::new();
    for recipe in way.tasks {
        if let Executor::Agent { charter, .. } = recipe.executor {
            match charter {
                AgentCharter::Named(name) => add_charter(&mut names, name),
                AgentCharter::Composed { instructions, parts } => {
                    for name in instructions {
                        add_charter(&mut names, name);
                    }
                    for part in parts {
                        add_charter(&mut names, part.file);
                    }
                }
            }
        }
    }
    names
}

fn add_charter(names: &mut Vec<Name>, name: Name) {
    if !names.contains(&name) {
        names.push(name);
    }
}
