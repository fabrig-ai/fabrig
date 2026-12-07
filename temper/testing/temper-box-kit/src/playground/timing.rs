//! Opt-in timings for the first laid start, on the box's real process boundary.
use crate::{boxed, ctl};
use skein_lib::{Duration, Time};
use skein_shell::Clock;
use std::{cell::Cell, path::Path, rc::Rc};

#[derive(Default)]
pub(crate) struct Timing {
    sent: Cell<Option<Time>>,
    offered: Cell<Option<Time>>,
    saved: Cell<Option<Time>>,
    ended: Cell<Option<Time>>,
    spawned: Cell<Option<Time>>,
    opened: Cell<Option<Time>>,
    group: Cell<Option<Time>>,
    serves: Cell<Option<Time>>,
    connected: Cell<Option<Time>>,
    running: Cell<Option<Time>>,
    chat: Cell<Option<Time>>,
    checkout: Cell<Option<Time>>,
    next: Cell<Option<Time>>,
}

impl Timing {
    pub(crate) fn next(&self) -> Option<Time> {
        self.next.get()
    }

    /// Keep a sample open for the checkout, not for the fake model's reply.
    pub(crate) fn waiting_on_checkout(&self, now: Time) -> bool {
        self.checkout.get().is_none()
            && self.chat.get().is_some_and(|chat| now < chat.saturating_add(Duration::from_secs(10)))
    }

    pub(crate) fn observe(&self, now: Time, data: &Path, calls: &ctl::Calls) {
        if self.sent.get().is_none() {
            return;
        }
        if self.running.get().is_none() {
            let serve = std::fs::read_to_string(data.join("box/logs/serve.log")).unwrap_or_default();
            keep(&self.offered, sample(&serve, "lay offered"));
            keep(&self.saved, sample(&serve, "image ready"));
            if let Some((_, restarted)) = serve.split_once(super::first_run::LAID) {
                keep(&self.ended, Some(now));
                keep(&self.opened, sample(restarted, "open"));
                keep(&self.connected, sample(restarted, "connected"));
            }
            let log = boxed::box_log(data);
            if log.matches("Starting serve\n").count() > 1 {
                keep(&self.spawned, Some(now));
            }
            if log.contains("Playground: starting\n") {
                keep(&self.group, Some(now));
            }
            if log.contains("Playground: started\n") {
                keep(&self.serves, Some(now));
            }
            if calls.ends().get(1).is_some_and(|answer| answer.stdout == b"running\n") {
                keep(&self.running, Some(now));
            }
        }
        if self.chat.get().is_some() && self.checkout.get().is_none() && checkout(data) {
            keep(&self.checkout, Some(now));
        }
        // Sample only while something is in flight, even when the box's log is quiet.
        self.next.set(
            (self.running.get().is_none() || self.waiting_on_checkout(now))
                .then(|| now.saturating_add(Duration::from_millis(2))),
        );
    }

    fn report(&self, data: &Path) {
        let serve = std::fs::read_to_string(data.join("box/logs/serve.log")).unwrap_or_default();
        for line in serve.lines().filter_map(|line| line.split_once("playground timing: ").map(|(_, sample)| sample)) {
            if [
                "place and forge seed",
                "expansion",
                "numbering",
                "forge:",
                "conversations",
                "rows",
                "image encoding",
                "image write",
            ]
            .iter()
            .any(|label| line.starts_with(label))
            {
                eprintln!("serve {line}");
            }
        }
        for (label, before, after) in [
            ("ctl dispatch to running", &self.sent, &self.running),
            ("ctl dispatch to lay offered (through drain and header)", &self.sent, &self.offered),
            ("lay offered to synced image", &self.offered, &self.saved),
            ("image ready through durable commit and close", &self.saved, &self.ended),
            ("laid exit to box's next start", &self.ended, &self.spawned),
            ("next start to restored open", &self.spawned, &self.opened),
            ("open to group start", &self.opened, &self.group),
            ("group start to serving", &self.group, &self.serves),
            ("serving to reconciled and connected", &self.serves, &self.connected),
            ("connected to ctl running", &self.connected, &self.running),
            ("first chat dispatch to cloned checkout", &self.chat, &self.checkout),
        ] {
            if let (Some(before), Some(after)) = (before.get(), after.get()) {
                eprintln!("{label}: {} us", after.saturating_since(before).as_nanos() / 1_000);
            } else {
                eprintln!("{label}: not observed");
            }
        }
    }
}

fn keep(mark: &Cell<Option<Time>>, sample: Option<Time>) {
    if mark.get().is_none() {
        mark.set(sample);
    }
}

fn sample(log: &str, name: &str) -> Option<Time> {
    let prefix = format!("playground timing: {name} at ");
    log.lines().find_map(|line| {
        let (_, digits) = line.split_once(&prefix)?;
        Some(Time::from_nanos(digits.strip_suffix(" ns")?.parse().ok()?))
    })
}

fn checkout(data: &Path) -> bool {
    let Ok(slots) = std::fs::read_dir(data.join("workspaces/workspaces")) else { return false };
    slots.filter_map(Result::ok).any(|slot| {
        // This is a public seed file, edited by the already-landed dependency
        // bump. Its arrival in a new checkout observes a clone of the laid tip.
        std::fs::read_to_string(slot.path().join("whiteboard/package.json"))
            .is_ok_and(|text| text.contains("\"typescript\":\"5.6.3\""))
    })
}

/// One diagnostic sample, no latency assertions and no credentials in its output.
pub fn whiteboard_box_laying_timing() {
    // Refuse to start a process story if the real-loop harness cannot open a ring.
    if let Err(why) = skein_shell::Kernel::open(skein_shell::Config { operations: 32 }) {
        eprintln!("Whiteboard box timing unavailable: {why}");
        return;
    }
    let scratch = skein_scratch::Scratch::new("whiteboard-box-timing");
    let paths = ["config", "data", "cache"].map(|name| scratch.path().join(name));
    let timing = Rc::new(Timing::default());
    let steps = vec![
        ctl::Step::Run(ctl::Call::sign_in()),
        ctl::Step::Then(Box::new({
            let timing = timing.clone();
            move |_| {
                timing.sent.set(Some(Clock::new().now().now));
                ctl::Call::new(&["playground", "start"])
            }
        })),
        ctl::Step::Then(Box::new({
            let timing = timing.clone();
            move |_| {
                timing.chat.set(Some(Clock::new().now().now));
                ctl::Call::new(&[
                    "chat",
                    "start",
                    "Snap shapes to a grid while dragging",
                    "--project",
                    "whiteboard",
                    "--as-allowed",
                    "--model",
                    "demo",
                    "--key",
                    "time-whiteboard-first-chat",
                    "--json",
                ])
            }
        })),
    ];
    let outcome =
        boxed::time_playground(scratch.path(), crate::forge_land::deployment_flags(&paths), steps, timing.clone());
    timing.report(&paths[1]);
    eprintln!("box diagnostic status: {:?}; completed ctl calls: {}", outcome.exit, outcome.calls.len());
}
