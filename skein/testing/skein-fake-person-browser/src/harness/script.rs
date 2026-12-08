//! Browser-specific script steps over one semantic face.
use super::{Play, ServerAction};
use crate::BrowserFace;
use skein_browser::boundary::Upload;
use skein_fake_person::{Face, Find, Found, Next, Person, Why};
use skein_lib::{Duration, Time};
use std::collections::VecDeque;
use std::fmt;
mod growth;
mod keep_box;
mod tabs;

/// Other tabs awaited as listed (skein/docs/design/ui/web/testing.md, 2).
#[derive(Clone, Debug)]
pub struct TabSeen {
    /// The tab's title, whole.
    pub title: Option<Box<[u8]>>,
    /// Bytes its address holds.
    pub address: Option<Box<[u8]>>,
    /// Whether it can reach its opener.
    pub opener: Option<bool>,
}

pub enum Step {
    /// Set the page viewport in CSS pixels before the next action.
    Viewport {
        width: u32,
        height: u32,
    },
    Tabs {
        tabs: Box<[TabSeen]>,
        within: Duration,
    },
    /// Follow the tab just seen at this path, without opening a new page or reloading it.
    AdoptTab(Box<[u8]>),
    /// Close the adopted tab and return to the person's first page.
    CloseTab,
    Run(super::Command),
    Exited {
        code: i32,
        within: Duration,
    },
    Person(skein_fake_person::Step<Box<[u8]>>),
    Keep {
        selector: Box<[u8]>,
        attribute: Option<Box<[u8]>>,
        name: Box<[u8]>,
    },
    KeepBox {
        find: skein_fake_person::Find,
        name: Box<[u8]>,
    },
    /// Keep a found node's viewport box as `x y width height` in whole CSS pixels.
    KeepRect {
        find: skein_fake_person::Find,
        name: Box<[u8]>,
    },
    StopServer,
    StartServer,
    Title(Box<[u8]>),
    Warned(bool),
    Key(skein_browser::boundary::Key),
    KeyWithShift(skein_browser::boundary::Key),
    Focused(skein_fake_person::Find),
    /// Await the found node pressed, within this long (skein/docs/design/ui/web/testing.md, 2).
    Pressed {
        find: skein_fake_person::Find,
        within: Duration,
    },
    Taller {
        find: skein_fake_person::Find,
        words: Box<[u8]>,
    },
    PressAt {
        find: skein_fake_person::Find,
        at: skein_browser::boundary::Point,
    },
    /// Arm the next chooser on this page, or cancel it with an empty list.
    Choose {
        files: Box<[Upload]>,
    },
    /// Drop files onto the found node's centre.
    Drop {
        find: Find,
        files: Box<[Upload]>,
    },
    /// Focus the found node and paste files into it.
    Paste {
        find: Find,
        files: Box<[Upload]>,
    },
    Compose {
        find: skein_fake_person::Find,
        words: Box<[u8]>,
    },
    Type {
        find: skein_fake_person::Find,
        words: Box<[u8]>,
    },
    Trouble {
        words: Box<[u8]>,
        within: Duration,
    },
    Request {
        method: skein_http::Method,
        path: Box<[u8]>,
        host: Box<[u8]>,
        headers: Vec<skein_ui_web::transport::Header>,
        body: Box<[u8]>,
        status: u16,
        within: Duration,
    },
    Reopen,
    Visit {
        origin: u32,
        path: Box<[u8]>,
    },
    Back,
    Forward,
    /// Read the page's address; the story fails unless its path, query kept, is this one.
    Address(Box<[u8]>),
}
#[derive(Clone, Copy)]
struct Bound {
    until: Time,
    within: Duration,
}
impl Bound {
    fn new(now: Time, within: Duration) -> Self {
        Self { until: now.saturating_add(within), within }
    }
}

enum Awaited {
    Trouble(Box<[u8]>),
    Status(u16),
}
enum Giving {
    Finding { find: Find, files: Box<[Upload]>, paste: bool },
    Sending,
}

// A lexical check for the forbidden nesting alone; Chromium parses the selector at the step.
fn nests_has(mut selector: &[u8]) -> bool {
    let mut depth = 0; // Parentheses still open since the first :has(.
    let mut quote = None;
    while let [byte, rest @ ..] = selector {
        let tail = selector;
        selector = rest;
        if *byte == b'\\' {
            selector = rest.get(1..).unwrap_or_default();
        } else if let Some(end) = quote {
            if *byte == end {
                quote = None;
            }
        } else if let [b'/', b'*', comment @ ..] = tail {
            selector = match comment.windows(2).position(|pair| pair == b"*/") {
                Some(end) => &comment[end + 2..],
                None => &[],
            };
        } else {
            match byte {
                b'\'' | b'"' => quote = Some(*byte),
                b':' => {
                    if let Some((name, after)) = rest.split_at_checked(4)
                        && name.eq_ignore_ascii_case(b"has(")
                    {
                        if depth != 0 {
                            return true;
                        }
                        depth = 1;
                        selector = after;
                    }
                }
                b'(' if depth != 0 => depth += 1,
                b')' if depth != 0 => depth -= 1,
                _ => {}
            }
        }
    }
    false
}

/// A keep selector refused at construction because it nests `:has()`.
#[derive(Debug, PartialEq, Eq)]
pub struct NestedHas {
    /// The refused selector, byte for byte.
    pub selector: Box<[u8]>,
}
impl fmt::Display for NestedHas {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "keep selector {} nests :has()", String::from_utf8_lossy(&self.selector))
    }
}

/// A browser story with keep selectors checked at construction (skein/docs/design/ui/web/testing.md, 2).
pub struct Script {
    steps: VecDeque<Step>,
    person: Option<Person<Box<[u8]>>>,
    person_until: Option<Time>,
    at: u32,
    action: Option<ServerAction>,
    title: Option<Box<[u8]>>,
    keeping: bool,
    commanding: bool,
    focused: Option<skein_fake_person::Find>,
    pressed: Option<(skein_fake_person::Find, Bound, bool)>,
    growth: Option<growth::Growth>,
    keep_box: Option<keep_box::KeepBox>,
    tabs: Option<tabs::Awaiting>,
    press: Option<(skein_fake_person::Find, skein_browser::boundary::Point)>,
    awaited: Option<(Bound, Awaited)>,
    request: Option<super::Asked>,
    status: Option<u16>,
    text: Option<(skein_fake_person::Find, Box<[u8]>, bool)>,
    giving: Option<Giving>,
}
impl Script {
    /// Make a script, panicking if a keep selector nests `:has()`.
    #[must_use]
    pub fn new(steps: Box<[Step]>) -> Self {
        match Self::try_new(steps) {
            Ok(script) => script,
            Err(refusal) => panic!("{refusal}"),
        }
    }

    /// Make a script, returning the first keep selector that nests `:has()`.
    pub fn try_new(mut steps: Box<[Step]>) -> Result<Self, NestedHas> {
        for step in &mut steps {
            if let Step::Keep { selector, .. } = step
                && nests_has(selector)
            {
                return Err(NestedHas { selector: std::mem::take(selector) });
            }
        }
        Ok(Self {
            steps: steps.into_vec().into(),
            person: None,
            person_until: None,
            at: 0,
            action: None,
            title: None,
            keeping: false,
            commanding: false,
            focused: None,
            pressed: None,
            press: None,
            growth: None,
            keep_box: None,
            tabs: None,
            text: None,
            giving: None,
            awaited: None,
            request: None,
            status: None,
        })
    }
    fn tabs_step(&mut self, face: &mut BrowserFace<'_>, now: Time) -> bool {
        let Some(mut tabs) = self.tabs.take() else { return false };
        if tabs.next(face, now) {
            self.at += 1;
        } else {
            self.tabs = Some(tabs);
        }
        true
    }
    fn await_step(&mut self, face: &mut BrowserFace<'_>, now: Time) -> bool {
        let Some((bound, awaited)) = self.awaited.take() else {
            return false;
        };
        let met = match &awaited {
            Awaited::Trouble(words) => face
                .trouble()
                .iter()
                .any(|text| !words.is_empty() && text.windows(words.len()).any(|part| part == words.as_ref())),
            Awaited::Status(status) => {
                if let Some(actual) = self.status
                    && actual != *status
                {
                    face.fail(format!("expected status {status}, saw {actual}"));
                    self.status = None;
                    self.at += 1;
                    return true;
                }
                self.status == Some(*status)
            }
        };
        if met {
            self.at += 1;
            self.status = None;
        } else if now >= bound.until {
            let words = match awaited {
                Awaited::Trouble(words) => format!("trouble containing {}", String::from_utf8_lossy(&words)),
                Awaited::Status(status) => format!("status {status}"),
            };
            face.expire(bound.within, format!("did not receive {words} within its bound"));
            self.at += 1;
        } else {
            self.awaited = Some((bound, awaited));
        }
        true
    }
    fn check_title(&mut self, face: &mut BrowserFace<'_>) -> Option<Next<Box<[u8]>>> {
        if let Some(title) = self.title.take() {
            match face.title(&title) {
                skein_fake_person::Found::Pending => {
                    self.title = Some(title);
                    return Some(Next::Wait { until: None });
                }
                skein_fake_person::Found::Absent => {
                    return Some(Next::Failed {
                        step: self.at,
                        why: skein_fake_person::Why::Missing {
                            find: skein_fake_person::Find::exactly_named(skein_ui::Role::Page, &title),
                        },
                    });
                }
                skein_fake_person::Found::Node(_) => {
                    self.at += 1;
                    return Some(Next::Wait { until: None });
                }
            }
        }
        None
    }
    fn grow(&mut self, face: &mut BrowserFace<'_>, now: Time) -> Option<Next<Box<[u8]>>> {
        if let Some(mut growth) = self.growth.take() {
            if growth.next(face, now) {
                self.at += 1;
            } else {
                self.growth = Some(growth);
            }
            return Some(Next::Wait { until: None });
        }
        None
    }
    fn press_at(&mut self, face: &mut BrowserFace<'_>) -> Option<Next<Box<[u8]>>> {
        let (find, at) = self.press.take()?;
        match skein_fake_person::Face::find(face, &find) {
            skein_fake_person::Found::Pending => self.press = Some((find, at)),
            skein_fake_person::Found::Absent => {
                return Some(Next::Failed { step: self.at, why: skein_fake_person::Why::Missing { find } });
            }
            skein_fake_person::Found::Node(node) => {
                if let Err(why) = face.press_at(node, at) {
                    face.fail(why);
                }
                self.at += 1;
            }
        }
        Some(Next::Wait { until: None })
    }
    fn give_files(&mut self, face: &mut BrowserFace<'_>) -> Option<Next<Box<[u8]>>> {
        match self.giving.take()? {
            Giving::Finding { find, files, paste } => match face.find(&find) {
                Found::Pending => self.giving = Some(Giving::Finding { find, files, paste }),
                Found::Absent => return Some(Next::Failed { step: self.at, why: Why::Missing { find } }),
                Found::Node(node) => {
                    if let Err(why) = face.give_files(node, files, paste) {
                        face.fail(why);
                    }
                    self.giving = Some(Giving::Sending);
                }
            },
            Giving::Sending => {
                if face.pending() {
                    self.giving = Some(Giving::Sending);
                } else {
                    self.at += 1;
                }
            }
        }
        Some(Next::Wait { until: None })
    }
    fn check_pressed(&mut self, face: &mut BrowserFace<'_>, now: Time) -> Option<Next<Box<[u8]>>> {
        let (find, bound, mut present) = self.pressed.take()?;
        match skein_fake_person::Face::find(face, &find) {
            skein_fake_person::Found::Pending => {}
            skein_fake_person::Found::Absent => present = false,
            skein_fake_person::Found::Node(node) => {
                present = true;
                if face.pressed(node) && now <= bound.until {
                    self.at += 1;
                    return Some(Next::Wait { until: None });
                }
            }
        }
        if now >= bound.until {
            let why = if present {
                format!("node {find:?} is not pressed within its bound")
            } else {
                format!("{:?}", skein_fake_person::Why::Missing { find })
            };
            face.expire(bound.within, why);
            self.at += 1;
            return Some(Next::Wait { until: None });
        }
        self.pressed = Some((find, bound, present));
        Some(Next::Wait { until: Some(bound.until) })
    }
    fn person_step(&mut self, face: &mut BrowserFace<'_>, now: Time) -> Option<Next<Box<[u8]>>> {
        let person = self.person.as_mut()?;
        self.person_until = None;
        match person.next(face, now) {
            Next::Done => {
                self.at += person.at();
                self.person = None;
                None
            }
            Next::Failed { step, why } => {
                if let Some(bound) = person.expired() {
                    face.expire(bound, format!("{why:?}"));
                    Some(Next::Wait { until: None })
                } else {
                    Some(Next::Failed { step: self.at + step, why })
                }
            }
            Next::Wait { until } => {
                self.person_until = until;
                Some(Next::Wait { until })
            }
            next @ Next::Do(_) => Some(next),
        }
    }
    fn check_focus(&mut self, face: &mut BrowserFace<'_>) -> Option<Next<Box<[u8]>>> {
        if let Some(find) = self.focused.take() {
            match skein_fake_person::Face::find(face, &find) {
                skein_fake_person::Found::Pending => {
                    self.focused = Some(find);
                    return Some(Next::Wait { until: None });
                }
                skein_fake_person::Found::Absent => {
                    return Some(Next::Failed { step: self.at, why: skein_fake_person::Why::Missing { find } });
                }
                skein_fake_person::Found::Node(node) => {
                    if !face.focused(node) {
                        face.fail(format!("node {find:?} is not focused"));
                    }
                    self.at += 1;
                    return Some(Next::Wait { until: None });
                }
            }
        }
        None
    }
}
impl Play for Script {
    #[expect(clippy::too_many_lines, reason = "one match lists the script's steps")]
    fn next(&mut self, face: &mut BrowserFace<'_>, now: Time) -> Next<Box<[u8]>> {
        if self.commanding {
            if face.command_done() {
                self.commanding = false;
                self.at += 1;
            }
            return Next::Wait { until: None };
        }
        if self.keeping {
            if face.kept_done() {
                self.keeping = false;
                self.at += 1;
            }
            return Next::Wait { until: None };
        }
        if self.tabs_step(face, now) {
            return Next::Wait { until: None };
        }
        if self.await_step(face, now) {
            return Next::Wait { until: None };
        }
        if let Some(keeping) = self.keep_box.take() {
            if keeping.next(face) {
                self.at += 1;
            } else {
                self.keep_box = Some(keeping);
            }
            return Next::Wait { until: None };
        }
        if let Some(next) = self.grow(face, now) {
            return next;
        }
        if let Some(next) = self.press_at(face) {
            return next;
        }
        if let Some(next) = self.give_files(face) {
            return next;
        }
        if let Some((find, words, compose)) = self.text.take() {
            match skein_fake_person::Face::find(face, &find) {
                skein_fake_person::Found::Pending => self.text = Some((find, words, compose)),
                skein_fake_person::Found::Absent => {
                    return Next::Failed { step: self.at, why: skein_fake_person::Why::Missing { find } };
                }
                skein_fake_person::Found::Node(node) => {
                    if let Err(why) = face.text(node, words, compose) {
                        face.fail(why);
                    }
                    self.at += 1;
                }
            }
            return Next::Wait { until: None };
        }
        if let Some(next) = self.check_pressed(face, now) {
            return next;
        }
        if let Some(next) = self.check_focus(face) {
            return next;
        }
        if let Some(next) = self.check_title(face) {
            return next;
        }
        if let Some(next) = self.person_step(face, now) {
            return next;
        }
        let Some(step) = self.steps.pop_front() else {
            return Next::Done;
        };
        match step {
            Step::Viewport { width, height } => {
                face.viewport(width, height);
                self.at += 1;
            }
            Step::Key(key) | Step::KeyWithShift(key) => {
                face.key(key, matches!(step, Step::KeyWithShift(_)));
                self.at += 1;
            }
            Step::Tabs { tabs, within } => {
                self.tabs = Some(tabs::Awaiting::new(tabs, Bound::new(now, within)));
                self.tabs_step(face, now);
            }
            Step::AdoptTab(path) => {
                face.adopt_tab(&path);
                self.at += 1;
            }
            Step::CloseTab => {
                face.close_tab();
                self.at += 1;
            }
            Step::Run(command) => {
                face.command(super::CommandAction::Run(command));
                self.commanding = true;
            }
            Step::Exited { code, within } => {
                face.command(super::CommandAction::Exit { code, within });
                self.commanding = true;
            }
            Step::Keep { selector, attribute, name } => {
                face.keep(selector, attribute, name);
                self.keeping = true;
            }
            Step::KeepBox { find, name } => self.keep_box = Some(keep_box::KeepBox::new(find, name, false)),
            Step::KeepRect { find, name } => self.keep_box = Some(keep_box::KeepBox::new(find, name, true)),
            Step::Address(path) => {
                face.read_address(&path);
                self.at += 1;
            }
            Step::Taller { find, words } => self.growth = Some(growth::Growth::new(find, words)),
            Step::PressAt { find, at } => self.press = Some((find, at)),
            Step::Focused(find) => self.focused = Some(find),
            Step::Pressed { find, within } => {
                self.pressed = Some((find, Bound::new(now, within), false));
                return self.check_pressed(face, now).expect("pressed step is waiting");
            }
            Step::Choose { files } => {
                face.choose(files);
                self.giving = Some(Giving::Sending);
            }
            Step::Drop { find, files } => self.giving = Some(Giving::Finding { find, files, paste: false }),
            Step::Paste { find, files } => self.giving = Some(Giving::Finding { find, files, paste: true }),
            Step::Compose { find, words } => self.text = Some((find, words, true)),
            Step::Type { find, words } => self.text = Some((find, words, false)),
            Step::Trouble { words, within } => {
                self.awaited = Some((Bound::new(now, within), Awaited::Trouble(words)));
                self.await_step(face, now);
            }
            Step::Request { method, path, host, headers, body, status, within } => {
                self.request = Some(super::Asked { method, path, host, headers, body });
                self.awaited = Some((Bound::new(now, within), Awaited::Status(status)));
            }
            Step::Visit { origin, path } => {
                face.visit(origin, &path);
                self.at += 1;
            }
            Step::Reopen => {
                face.reopen();
                self.at += 1;
            }
            Step::Back | Step::Forward => {
                face.history(if matches!(step, Step::Forward) {
                    skein_browser::boundary::Go::Forward
                } else {
                    skein_browser::boundary::Go::Back
                });
                self.at += 1;
            }
            Step::Person(step) => {
                let mut steps = vec![step];
                while matches!(self.steps.front(), Some(Step::Person(_))) {
                    let Some(Step::Person(step)) = self.steps.pop_front() else { unreachable!("person step") };
                    steps.push(step);
                }
                self.person = Some(Person::new(steps.into()));
            }
            Step::Warned(expected) => {
                let warned = face.warned();
                if warned != expected {
                    face.fail(format!("last go warned {warned}, expected {expected}"));
                }
                self.at += 1;
            }
            Step::Title(words) => self.title = Some(words),
            Step::StopServer => {
                self.action = Some(ServerAction::Stop);
                self.at += 1;
            }
            Step::StartServer => {
                self.action = Some(ServerAction::Start);
                self.at += 1;
            }
        }
        Next::Wait { until: None }
    }
    fn next_wake(&self, face: &BrowserFace<'_>, now: Time, runnable: bool) -> Option<Time> {
        let bound = self
            .person_until
            .into_iter()
            .chain(self.pressed.as_ref().map(|(_, bound, _)| bound.until))
            .chain(self.awaited.as_ref().map(|(bound, _)| bound.until))
            .chain(self.growth.as_ref().and_then(growth::Growth::until))
            .chain(self.tabs.as_ref().map(|tabs| tabs.wake(face.pending())))
            .min();
        let resume = if !runnable || self.awaited.is_some() || self.commanding || self.keeping || self.tabs.is_some() {
            None
        } else if let Some(growth) = &self.growth {
            Some(growth.poll())
        } else {
            face.look_wake().or(self.person_until).or(Some(now))
        };
        bound.into_iter().chain(resume).min()
    }
    fn expected(&self) -> Vec<Box<[u8]>> {
        self.steps
            .iter()
            .filter_map(|step| if let Step::Trouble { words, .. } = step { Some(words.clone()) } else { None })
            .collect()
    }
    fn request(&mut self) -> Option<super::Asked> {
        self.request.take()
    }
    fn answered(&mut self, status: u16) {
        self.status = Some(status);
    }
    fn at(&self) -> u32 {
        self.at + self.person.as_ref().map_or(0, Person::at)
    }
    fn check_deadline(&mut self, face: &mut BrowserFace<'_>, now: Time) {
        self.tabs_step(face, now);
        if self.pressed.as_ref().is_some_and(|(_, bound, _)| now >= bound.until) {
            self.check_pressed(face, now);
        }
        // A bounded person wait can expire while its find is still pending.
        if self.person_until.is_some_and(|until| now >= until) {
            self.person_step(face, now);
        }
        if self.commanding && face.command_done() {
            self.commanding = false;
            self.at += 1;
        }
        if self.keeping && face.kept_done() {
            self.keeping = false;
            self.at += 1;
        }
        if self.awaited.as_ref().is_some_and(|(bound, _)| self.status.is_some() || now >= bound.until) {
            self.await_step(face, now);
        }
        if self.growth.as_ref().is_some_and(|growth| growth.expire(face, now)) {
            self.growth = None;
            self.at += 1;
        }
    }
    fn server_action(&mut self) -> Option<ServerAction> {
        self.action.take()
    }
}

#[cfg(test)]
mod tests;
