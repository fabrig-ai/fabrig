//! The host drives the binary's service table.
//! Start refusals name their cause.
//! Pass lengths use a separate host clock, apart from the service's clock.
use crate::Served;
use skein_io::kernel::{Complete, Exit, Submit};
use skein_lib::{Queue, Time, Wall};
use std::{
    io::{self, Write},
    net::SocketAddr,
    os::unix::{ffi::OsStrExt, fs::MetadataExt},
    path::{Path, PathBuf},
};
use temper_service_core::long_pass::{LONG_PASS, LongPass, Part, Watch};
use temper_shell::box_connect::{FallbackBase, ManagedSource, Publisher, Reason};
use temper_shell::directories::Directories;
use temper_shell::directories::EnvironmentEntry;
use temper_shell::link_file;

pub type UpgradeReport<S> = fn(&S, &str, &Directories, &[u8]) -> Option<(String, u8)>;

/// A supervised serve's live handoff.
/// `None` from the adapter means it never adopted the supervisor's pipes.
#[derive(Clone, Copy)]
pub enum BoxConnect {
    Waiting,
    Eligible { deployment: [u8; 16], address: SocketAddr },
    Ineligible(Reason),
    Stopping,
}

struct Handoff {
    runtime: Option<PathBuf>,
    fallback_base: FallbackBase,
    source: Option<ManagedSource>,
    publisher: Option<Publisher>,
    attempted: bool,
    // The ordinary native link path can also be used by a successor.
    kept: Option<(u64, u64)>,
}

pub struct Host<S> {
    pub service: S,
    served: Served<S>,
    upgrade: Option<UpgradeReport<S>>,
    binary: String,
    directories: Directories,
    pub(super) store: Box<[u8]>,
    link_file: Option<PathBuf>,
    handoff: Option<Handoff>,
    pub(super) output: Box<dyn Write>,
    output_failed: bool,
    wait_check: bool,
    cut_at_listen: Option<std::path::PathBuf>,
    pub(super) disk: Option<super::disk::Budget>,
    now: Time,
    watch: Watch,
    clock: skein_shell::Clock,
}
impl<S> Host<S> {
    #[must_use]
    pub fn new(service: S, served: Served<S>, directories: Directories) -> Self {
        Self::with_binary("temper", service, served, directories, &[])
    }
    #[must_use]
    pub fn with_binary(
        binary: &str,
        service: S,
        served: Served<S>,
        directories: Directories,
        environment: &[EnvironmentEntry],
    ) -> Self {
        let store = directories.data.clone();
        Self {
            service,
            served,
            upgrade: None,
            binary: binary.into(),
            directories,
            store,
            link_file: None,
            handoff: None,
            output: Box::new(io::stdout()),
            output_failed: false,
            // QA launches sanitized child environments. Test/debug programs
            // always check; release programs can opt in with the same flag.
            wait_check: wait_check(environment, cfg!(debug_assertions)),
            cut_at_listen: super::restart_fault::marker(environment),
            disk: None,
            now: Time::ZERO,
            watch: Watch::new(),
            clock: skein_shell::Clock::new(),
        }
    }
    pub(super) fn ending(&self) -> (String, u8) {
        (self.served.ending)(&self.service, &self.binary, self.output_failed, &self.directories, &self.store)
    }
    pub(super) fn serve_links(&mut self, environment: &[EnvironmentEntry]) {
        self.link_file = super::local_link(&self.directories, environment);
        if self.served.box_connect.and_then(|state| state(&self.service)).is_some() {
            let runtime = temper_shell::environment::XDG_RUNTIME_DIR.value(environment).map(super::path);
            self.handoff = Some(Handoff {
                runtime: runtime.map(Path::to_owned),
                fallback_base: FallbackBase::default(),
                source: None,
                publisher: None,
                attempted: false,
                kept: None,
            });
        }
    }

    fn link_path(&self) -> Option<&Path> {
        self.handoff
            .as_ref()
            .and_then(|handoff| handoff.source.as_ref())
            .map(ManagedSource::path)
            .or(self.link_file.as_deref())
    }

    fn keep_link(&self, url: &[u8], diagnostics: &mut dyn Write) -> bool {
        let Some(path) = self.link_path() else { return false };
        match link_file::keep(path, url, skein_shell::effective_user()) {
            Ok(()) => true,
            Err(why) => {
                self.link_warning(diagnostics, &format!("link file {why}"));
                false
            }
        }
    }

    fn link_warning(&self, diagnostics: &mut dyn Write, why: &str) {
        // Handoff failures must not stop serve, even if diagnostics are closed.
        let _ = writeln!(diagnostics, "{} serve: {why}", self.binary);
    }

    fn prepare_source(&mut self, diagnostics: &mut dyn Write) {
        if let Some(handoff) = &mut self.handoff
            && handoff.source.is_none()
        {
            let data = super::path(&self.directories.data);
            match ManagedSource::prepare_with_fallback_base(data, handoff.runtime.as_deref(), &handoff.fallback_base) {
                Ok(source) => handoff.source = Some(source),
                Err(why) => self.link_warning(diagnostics, &why),
            }
        }
    }

    fn publish_box(&mut self, state: BoxConnect, diagnostics: &mut dyn Write) {
        let Some(handoff) = &mut self.handoff else { return };
        if handoff.attempted {
            return;
        }
        let data = super::path(&self.directories.data);
        let result = match state {
            BoxConnect::Eligible { deployment, address } => {
                let Some(source) = &handoff.source else { return };
                Publisher::eligible(data, deployment, address, source)
            }
            BoxConnect::Ineligible(reason) => Publisher::ineligible(data, reason),
            BoxConnect::Waiting | BoxConnect::Stopping => return,
        };
        handoff.attempted = true;
        match result {
            Ok(publisher) => handoff.publisher = Some(publisher),
            Err(why) => self.link_warning(diagnostics, &why),
        }
    }

    fn finish_handoff(&mut self, diagnostics: &mut dyn Write) {
        let kept_path = self.link_path().map(Path::to_owned);
        let Some(handoff) = &mut self.handoff else { return };
        if let Some(publisher) = handoff.publisher.take()
            && let Err(why) = publisher.withdraw()
        {
            let _ = writeln!(diagnostics, "{} serve: {why}", self.binary);
        }
        if let (Some(path), Some(kept)) = (kept_path, handoff.kept.take())
            && link_inode(&path) == Some(kept)
        {
            link_file::forget(&path);
        }
        if let Some(source) = handoff.source.take() {
            source.finish();
        }
        // Do not clean the path again after the kernel has released the store.
        self.link_file = None;
    }

    pub(super) fn finish_links(&mut self) {
        if self.handoff.is_some() {
            self.finish_handoff(&mut io::stderr());
        } else if let Some(path) = self.link_file.take() {
            link_file::forget(&path);
        }
    }
}

impl<S> Host<S> {
    /// Upgrade refusals name the checked directory, not the configured data directory.
    #[must_use]
    pub fn for_upgrade(
        binary: &str,
        service: S,
        served: Served<S>,
        directories: Directories,
        store: Box<[u8]>,
        report: UpgradeReport<S>,
    ) -> Self {
        let mut host = Self::with_binary(binary, service, served, directories, &[]);
        host.store = store;
        host.upgrade = Some(report);
        host
    }
}

fn link_inode(path: &Path) -> Option<(u64, u64)> {
    let file = std::fs::symlink_metadata(path).ok()?;
    file.is_file().then(|| (file.dev(), file.ino()))
}

pub(crate) fn wait_check(environment: &[EnvironmentEntry], debug: bool) -> bool {
    debug || crate::WAIT_CHECK.value(environment).is_some()
}

impl<S> skein_shell::Host for Host<S> {
    fn iterate(&mut self, now: Time, wall: Wall) {
        self.now = now;
        if let (Some(disk), Some(apply)) = (&mut self.disk, self.served.set_local_places)
            && now >= disk.next
        {
            let places = disk.sample(std::path::Path::new(std::ffi::OsStr::from_bytes(&self.directories.data)), now);
            apply(&mut self.service, places);
        }
        self.watch.begin(self.clock.now().now);
        for &stage in self.served.stages {
            (self.served.iterate_stage)(&mut self.service, stage, now, wall);
            self.watch.ended(Part::Service(stage), self.clock.now().now);
        }
        (self.served.resolve)(&mut self.service);
        self.watch.ended(Part::Names, self.clock.now().now);
    }
    fn completions(&mut self) -> &mut Queue<Complete> {
        (self.served.completions)(&mut self.service)
    }
    fn submissions(&mut self) -> &mut Queue<Submit> {
        (self.served.submissions)(&mut self.service)
    }
    fn work_pending(&self, now: Time) -> bool {
        (self.served.work_pending)(&self.service, now)
    }
    fn next_mechanism_deadline(&self) -> Option<Time> {
        (self.served.next_mechanism_deadline)(&self.service)
    }
    fn next_policy_deadline(&self) -> Option<Time> {
        skein_lib::earliest((self.served.next_policy_deadline)(&self.service), self.disk.as_ref().map(|disk| disk.next))
    }
    fn is_empty(&self) -> bool {
        (self.served.is_empty)(&self.service)
    }
    fn operations(&self) -> u32 {
        (self.served.operations)(&self.service)
    }
    fn exit(&self) -> Option<Exit> {
        self.exit_with(|lines| print!("{lines}"), |lines| eprint!("{lines}"))
    }
    fn drain(&mut self) {
        self.drain_with(&mut io::stderr(), Self::keep_link);
    }
}

impl<S> Host<S> {
    fn exit_with(&self, stdout: impl FnOnce(&str), mut stderr: impl FnMut(&str)) -> Option<Exit> {
        if !(self.served.is_empty)(&self.service) {
            return None;
        }
        if let Some((lines, code)) =
            self.upgrade.and_then(|report| report(&self.service, &self.binary, &self.directories, &self.store))
        {
            stdout(&lines);
            return Some(Exit::Code(code));
        }
        if let Some(long) = self.watch.held() {
            stderr(&long_pass_line(&self.binary, long));
        }
        let (lines, code) = self.ending();
        stderr(&lines);
        Some(Exit::Code(code))
    }

    fn drain_with(&mut self, diagnostics: &mut dyn Write, keep: impl FnMut(&Self, &[u8], &mut dyn Write) -> bool) {
        (self.served.handover)(&mut self.service, &self.directories);
        while let Some((lines, clients)) = (self.served.listening)(&mut self.service, &self.binary) {
            diagnostics.write_all(lines.as_bytes()).expect("printing to stderr failed");
            if self.wait_check && clients {
                super::restart_fault::cut_at_listen(self.cut_at_listen.as_deref());
            }
        }
        while let Some(lines) = (self.served.note)(&mut self.service, &self.binary) {
            if self
                .upgrade
                .and_then(|report| report(&self.service, &self.binary, &self.directories, &self.store))
                .is_none()
            {
                diagnostics.write_all(lines.as_bytes()).expect("printing to stderr failed");
            }
        }
        while let Some(link) = (self.served.link)(&mut self.service) {
            if self
                .output
                .write_all(&link)
                .and_then(|()| self.output.write_all(b"\n"))
                .and_then(|()| self.output.flush())
                .is_err()
            {
                self.output_failed = true;
                (self.served.shutdown)(&mut self.service);
            }
        }
        self.drain_local_links(diagnostics, keep);
        if self.wait_check {
            (self.served.check_wait_boundary)(&self.service, self.now);
        }
        self.watch.ended(Part::Drain, self.clock.now().now);
        if let Some(long) = self.watch.pass_ended() {
            diagnostics.write_all(long_pass_line(&self.binary, long).as_bytes()).expect("printing to stderr failed");
        }
    }

    fn drain_local_links(
        &mut self,
        diagnostics: &mut dyn Write,
        mut keep: impl FnMut(&Self, &[u8], &mut dyn Write) -> bool,
    ) {
        let state = self.handoff.as_ref().and(self.served.box_connect).and_then(|state| state(&self.service));
        if let Some(BoxConnect::Stopping) = state {
            // drive drains before giving the kernel the service's submissions.
            self.finish_handoff(diagnostics);
            while (self.served.local_link)(&mut self.service).is_some() {}
            return;
        }
        if let Some(refusal @ BoxConnect::Ineligible(_)) = state {
            self.publish_box(refusal, diagnostics);
        }
        while let Some(link) = (self.served.local_link)(&mut self.service) {
            if let Some(BoxConnect::Eligible { .. }) = state {
                self.prepare_source(diagnostics);
            }
            if keep(self, &link, diagnostics) && self.handoff.is_some() {
                let inode = self.link_path().and_then(link_inode);
                if let Some(handoff) = &mut self.handoff {
                    handoff.kept = inode;
                }
                if let Some(state @ BoxConnect::Eligible { .. }) = state {
                    self.publish_box(state, diagnostics);
                }
            }
        }
    }
}

fn long_pass_line(binary: &str, long: LongPass) -> String {
    use std::fmt::Write as _;
    let mut line = format!(
        "{binary} serve: long pass: {} ms, {} {} ms of it, past the {} ms bound",
        long.took.as_millis(),
        long.part.name(),
        long.part_took.as_millis(),
        LONG_PASS.as_millis(),
    );
    if long.more != 0 {
        write!(line, "; {} more since the last line", long.more).expect("format long pass count");
    }
    line.push('\n');
    line
}
#[test]
fn long_pass_line_names_the_pass_its_longest_part_and_the_bound() {
    let long = LongPass {
        took: skein_lib::Duration::from_millis(1250),
        part: Part::Service(temper_service_core::Stage::Engine),
        part_took: skein_lib::Duration::from_millis(1200),
        more: 0,
    };
    assert_eq!(
        long_pass_line("temper", long),
        "temper serve: long pass: 1250 ms, engine 1200 ms of it, past the 1000 ms bound\n"
    );
}

#[test]
fn long_pass_line_counts_the_other_long_passes() {
    let long = LongPass {
        took: skein_lib::Duration::from_millis(1250),
        part: Part::Service(temper_service_core::Stage::Engine),
        part_took: skein_lib::Duration::from_millis(1200),
        more: 3,
    };
    assert_eq!(
        long_pass_line("temper", long),
        "temper serve: long pass: 1250 ms, engine 1200 ms of it, past the 1000 ms bound; 3 more since the last line\n"
    );
}
#[cfg(test)]
pub(super) mod adapter_tests {
    use super::*;
    use skein_shell::Host as _;

    pub(crate) struct OneStage {
        stages: u32,
        at: Option<Time>,
        stopped: bool,
        connect: Option<BoxConnect>,
        completions: Queue<Complete>,
        submissions: Queue<Submit>,
        links: Queue<Box<[u8]>>,
        local_links: Queue<Box<[u8]>>,
        notes: Queue<&'static str>,
    }
    impl OneStage {
        fn new() -> Self {
            Self {
                stages: 0,
                at: None,
                stopped: false,
                connect: None,
                completions: Queue::uncapped(),
                submissions: Queue::uncapped(),
                links: Queue::uncapped(),
                local_links: Queue::uncapped(),
                notes: Queue::uncapped(),
            }
        }
    }
    pub(crate) const SERVED: Served<OneStage> = Served {
        set_local_places: None,
        with_kernel: None,
        stages: &[temper_service_core::Stage::Route],
        iterate_stage: |service, stage, now, wall| {
            assert_eq!(stage, temper_service_core::Stage::Route);
            service.at = Some(now);
            assert_eq!(wall, Wall::EPOCH);
            service.stages += 1;
        },
        resolve: |_| {},
        completions: |service| &mut service.completions,
        submissions: |service| &mut service.submissions,
        operations: |_| 7,
        work_pending: |service, _| service.stages == 0,
        next_mechanism_deadline: |_| Some(Time::ZERO),
        next_policy_deadline: |_| None,
        is_empty: |service| service.stages == 1,
        shutdown: |service| service.stopped = true,
        ending: |service, binary, failed, _, store| {
            assert_eq!(service.stages, 1);
            assert_eq!(binary, "own-service");
            assert_eq!(store, b"/d");
            (format!("{binary}: one stage ended\n"), u8::from(failed))
        },
        handover: |_, _| {},
        listening: |_, _| None,
        note: |service, binary| service.notes.pop().map(|note| format!("{binary} serve: {note}\n")),
        link: |service| service.links.pop(),
        local_link: |service| service.local_links.pop(),
        box_connect: Some(|service| {
            service.connect.map(|state| if service.stopped { BoxConnect::Stopping } else { state })
        }),
        check_wait_boundary: |service, _| assert_eq!(service.stages, 1),
        adopt_listener: |_, _, _| Ok(()),
        adopt_signals: |_, _| Ok(()),
    };
    fn directories() -> Directories {
        let arguments = ["--config", "/c", "--data", "/d", "--cache", "/k"].map(|word| Box::from(word.as_bytes()));
        temper_shell::directories::resolve(&arguments, &[], b"/").expect("directories").0
    }
    fn host() -> Host<OneStage> {
        Host::with_binary("own-service", OneStage::new(), SERVED, directories(), &[])
    }

    #[test]
    fn an_upgrade_report_exits_with_only_stdout() {
        const REPORT: &str = "temper-box upgrade: the deployment could not be read\n";
        let service = OneStage { stages: 1, ..OneStage::new() };
        let host = Host::for_upgrade(
            "temper-box",
            service,
            SERVED,
            directories(),
            b"/state".as_slice().into(),
            |_, _, _, _| Some((REPORT.into(), 1)),
        );
        let mut stdout = String::new();
        let mut stderr = String::new();
        assert_eq!(host.exit_with(|lines| stdout.push_str(lines), |lines| stderr.push_str(lines)), Some(Exit::Code(1)));
        assert_eq!(stdout, REPORT);
        assert!(stderr.is_empty(), "unexpected stderr: {stderr:?}");
    }
    #[test]
    fn supplied_service_stage_and_ending_drive_the_host() {
        let mut host = host();
        assert_eq!(host.exit(), None);
        assert!(host.work_pending(Time::ZERO));
        assert_eq!(host.operations(), 7);
        assert_eq!(host.next_mechanism_deadline(), Some(Time::ZERO));
        assert_eq!(host.next_policy_deadline(), None);
        assert!(host.completions().is_empty());
        assert!(host.submissions().is_empty());
        let now = host.clock.now().now;
        host.iterate(now, Wall::EPOCH);
        host.drain();
        assert_eq!(host.service.at, Some(now));
        assert!(host.is_empty());
        assert!(!host.work_pending(Time::ZERO));
        assert_eq!(host.ending(), ("own-service: one stage ended\n".into(), 0));
        assert_eq!(host.exit(), Some(Exit::Code(0)));
    }
    #[test]
    fn pass_measurement_uses_host_time_not_service_time() {
        let mut host = host();
        let before = host.clock.now().now;
        host.iterate(Time::ZERO, Wall::EPOCH);
        assert_eq!(host.service.at, Some(Time::ZERO), "the service keeps its supplied time");
        // At most one host second from before this pass is not a long pass,
        // regardless of how far the service's clock is from the host's.
        host.watch.ended(Part::Drain, before.saturating_add(LONG_PASS));
        assert_eq!(host.watch.pass_ended(), None);
    }

    #[test]
    fn supplied_notes_print_in_order_under_the_binarys_prefix() {
        let mut host = host();
        host.service.notes.push("first fixed line");
        host.service.notes.push("second fixed line");
        let now = host.clock.now().now;
        host.iterate(now, Wall::EPOCH);
        let mut diagnostics = Vec::new();
        host.drain_with(&mut diagnostics, Host::keep_link);
        assert_eq!(diagnostics, b"own-service serve: first fixed line\nown-service serve: second fixed line\n");
        assert!(host.service.notes.is_empty());
    }

    #[derive(Clone, Default)]
    struct RecordedOutput(std::rc::Rc<std::cell::RefCell<Vec<u8>>>);
    impl Write for RecordedOutput {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.0.borrow_mut().write(bytes)
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn only_a_local_link_event_rewrites_the_kept_link() {
        const LOCAL: &[u8] = b"http://local/kept";
        const FRESH: &[u8] = b"http://local/fresh";
        let mut host = host();
        let stdout = RecordedOutput::default();
        host.output = Box::new(stdout.clone());
        host.iterate(Time::ZERO, Wall::EPOCH);
        let mut kept = Vec::new();
        host.service.local_links.push(LOCAL.into());
        host.drain_with(&mut io::sink(), |_, link, _| {
            kept.push(Box::<[u8]>::from(link));
            true
        });
        let expected = [Box::<[u8]>::from(LOCAL)];
        assert_eq!(kept, expected);

        host.service.links.push(FRESH.into());
        host.drain_with(&mut io::sink(), |_, link, _| {
            kept.push(Box::<[u8]>::from(link));
            true
        });
        assert_eq!(stdout.0.borrow().as_slice(), b"http://local/fresh\n");
        assert_eq!(kept, expected, "the printed refresh never reaches the local writer");
    }

    const DEPLOYMENT: [u8; 16] = [41; 16];
    const LIVE: &str = "box/connect/live";

    fn serving(scratch: &Path, runtime: bool, connect: Option<BoxConnect>) -> Host<OneStage> {
        let data = scratch.join("data");
        temper_shell::directories::make_private(&data, skein_shell::effective_user()).expect("private test data");
        let mut directories = directories();
        directories.data = data.as_os_str().as_bytes().into();
        let environment = if runtime {
            vec![(b"XDG_RUNTIME_DIR".as_slice().into(), scratch.join("run").as_os_str().as_bytes().into())]
        } else {
            Vec::new()
        };
        let service = OneStage { stages: 1, connect, ..OneStage::new() };
        let mut host = Host::with_binary("own-service", service, SERVED, directories, &environment);
        host.serve_links(&environment);
        host
    }

    fn eligible(address: SocketAddr) -> BoxConnect {
        BoxConnect::Eligible { deployment: DEPLOYMENT, address }
    }

    fn fixture_link(address: SocketAddr, letter: char) -> Box<[u8]> {
        let secret = letter.to_string().repeat(42);
        format!("http://{address}/sign-in?secret={secret}A").into_bytes().into_boxed_slice()
    }

    #[test]
    fn standalone_keeps_its_native_link_but_never_publishes() {
        let scratch = skein_scratch::Scratch::new("standalone-link");
        let mut host = serving(scratch.path(), true, None);
        let link = fixture_link(([127, 0, 0, 1], 37001).into(), 'A');
        host.service.local_links.push(link.clone());
        host.drain_with(&mut io::sink(), Host::keep_link);
        let path = host.link_path().expect("standalone native path");
        assert!(link_file::read(path, skein_shell::effective_user()).expect("native link").expose() == link.as_ref());
        assert!(!scratch.path().join("data").join(LIVE).exists(), "standalone wrote no publication");
        host.finish_links();
    }

    #[test]
    fn a_ready_box_publishes_only_after_keeping_its_own_local_link() {
        use temper_shell::box_connect::Lease;

        let scratch = skein_scratch::Scratch::new("supervised-link");
        let mut host = serving(scratch.path(), true, Some(BoxConnect::Waiting));
        let data = scratch.path().join("data");
        let address: SocketAddr = "[::1]:37002".parse().expect("assigned fixture address");
        let browser = fixture_link(address, 'A');
        let local = fixture_link(address, 'B');
        let output = RecordedOutput::default();
        host.output = Box::new(output.clone());
        host.service.links.push(browser.clone());
        host.drain_with(&mut io::sink(), Host::keep_link);
        host.service.connect = Some(eligible(address));
        host.drain_with(&mut io::sink(), Host::keep_link);
        assert!(Lease::open(&data).is_err(), "readiness and a printed link are not a keep");

        let path = host.link_path().expect("native path").to_owned();
        temper_shell::directories::make_private(&path, skein_shell::effective_user())
            .expect("prevent native link rename");
        host.service.local_links.push(local.clone());
        host.drain_with(&mut io::sink(), Host::keep_link);
        assert!(Lease::open(&data).is_err(), "a failed keep cannot publish");
        std::fs::remove_dir(&path).expect("allow native link rename");
        host.service.local_links.push(local.clone());
        host.drain_with(&mut io::sink(), Host::keep_link);
        let lease = Lease::open(&data).expect("live handoff after successful keep");
        assert_eq!(
            (lease.data(), lease.deployment(), lease.address()),
            (data.canonicalize().expect("data").as_path(), DEPLOYMENT, address)
        );
        assert!(lease.read_link(|_, bytes| Some(bytes == local.as_ref())).expect("reader uses the kept file"));
        assert!(output.0.borrow().strip_suffix(b"\n") == Some(browser.as_ref()), "only the browser link printed");

        // The stopping service has queued the listener close in this turn.
        host.service.stopped = true;
        let listener = skein_io::kernel::Fd::new(77);
        host.service
            .submissions
            .push(Submit { op: skein_lib::Token::new(1), kind: skein_io::kernel::Op::Close { fd: listener } });
        host.drain_with(&mut io::sink(), Host::keep_link);
        assert!(lease.check().is_err(), "old lease withdrawn before listener close submission");
        assert!(!data.join(LIVE).exists());
        assert!(matches!(host.submissions().pop().expect("close waiting for submission").kind,
            skein_io::kernel::Op::Close { fd } if fd == listener));
    }

    #[test]
    fn a_ready_refusal_needs_no_link_and_leaks_no_address() {
        use temper_shell::box_connect::Lease;

        let scratch = skein_scratch::Scratch::new("handoff-refusal");
        let data = scratch.path().join("data");
        for (reason, words) in [
            (Reason::PublicOrigin, "the selected Box has a public origin"),
            (Reason::NonLoopback, "the selected Box does not listen on loopback"),
            (Reason::LocalSignInDisabled, "local sign-in is disabled in the selected Box"),
        ] {
            let mut host = serving(scratch.path(), false, Some(BoxConnect::Waiting));
            host.drain_with(&mut io::sink(), Host::keep_link);
            assert!(!data.join(LIVE).exists(), "not ready");
            host.service.connect = Some(BoxConnect::Ineligible(reason));
            host.drain_with(&mut io::sink(), Host::keep_link);
            assert_eq!(Lease::open(&data).err().expect("reason alone, no lease"), words);
            assert!(host.handoff.as_ref().expect("supervised").source.is_none());
            host.finish_links();
        }
    }

    #[test]
    fn a_failed_publication_never_stops_the_service_or_its_native_keeps() {
        use temper_shell::box_connect::Lease;

        let scratch = skein_scratch::Scratch::new("handoff-failure");
        let address = ([127, 0, 0, 1], 37003).into();
        let mut host = serving(scratch.path(), true, Some(eligible(address)));
        let data = scratch.path().join("data");
        temper_shell::directories::make_private(&data.join(LIVE), skein_shell::effective_user())
            .expect("a private directory in the live leaf prevents rename");
        host.service.local_links.push(fixture_link(address, 'A'));
        let mut diagnostics = Vec::new();
        host.drain_with(&mut diagnostics, Host::keep_link);
        assert!(Lease::open(&data).is_err());
        assert!(String::from_utf8_lossy(&diagnostics).contains("could not publish the live Box handoff"));
        let next = fixture_link(address, 'B');
        host.service.local_links.push(next.clone());
        host.drain_with(&mut io::sink(), Host::keep_link);
        assert!(!host.service.stopped);
        let path = host.link_path().expect("ordinary path remains in use");
        assert!(link_file::read(path, skein_shell::effective_user()).expect("native link").expose() == next.as_ref());
        host.finish_links();
    }

    #[test]
    fn a_stopping_host_leaves_the_successors_publication_and_link() {
        use temper_shell::box_connect::Lease;

        let scratch = skein_scratch::Scratch::new("handoff-replaced");
        let address = ([127, 0, 0, 1], 37004).into();
        let mut host = serving(scratch.path(), true, Some(eligible(address)));
        let data = scratch.path().join("data");
        host.service.local_links.push(fixture_link(address, 'A'));
        host.drain_with(&mut io::sink(), Host::keep_link);
        let old = Lease::open(&data).expect("first publication");

        let source = ManagedSource::prepare(&data, Some(&scratch.path().join("run"))).expect("successor source");
        let next = fixture_link(address, 'B');
        link_file::keep(source.path(), &next, skein_shell::effective_user()).expect("successor link keep");
        let successor = Publisher::eligible(&data, DEPLOYMENT, address, &source).expect("successor publication");
        host.service.stopped = true;
        host.drain_with(&mut io::sink(), Host::keep_link);
        assert!(old.check().is_err(), "the replaced lease cannot authorize even the same port");
        let current = Lease::open(&data).expect("old host does not remove a successor");
        assert!(
            current
                .read_link(|_, bytes| Some(bytes == next.as_ref()))
                .expect("old host does not remove the successor's native link")
        );
        successor.withdraw().expect("withdraw successor");
        link_file::forget(source.path());
        source.finish();
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn the_private_temporary_source_is_readable_until_stop() {
        use temper_shell::box_connect::Lease;

        let scratch = skein_scratch::Scratch::new("handoff-temporary");
        let base = FallbackBase::at(scratch.path());
        let address = ([127, 0, 0, 1], 37004).into();
        let mut host = serving(scratch.path(), false, Some(eligible(address)));
        host.handoff.as_mut().expect("managed host").fallback_base = base.clone();
        let local = fixture_link(address, 'A');
        host.service.local_links.push(local.clone());
        host.drain_with(&mut io::sink(), Host::keep_link);
        let lease =
            Lease::open_with_fallback_base(&scratch.path().join("data"), &base).expect("Box with no XDG runtime");
        let root = host.link_path().expect("fallback path").ancestors().nth(2).expect("runtime root").to_owned();
        assert_eq!(root.parent(), Some(scratch.path()));
        assert!(!root.starts_with(lease.data()), "temporary runtime is outside the canonical store");
        assert!(lease.read_link(|_, bytes| Some(bytes == local.as_ref())).expect("private temporary link"));
        host.service.stopped = true;
        host.drain_with(&mut io::sink(), Host::keep_link);
        assert!(lease.check().is_err());
        assert!(!root.exists(), "stop releases the fresh private runtime");
    }

    struct BrokenOutput;
    impl Write for BrokenOutput {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            Err(io::ErrorKind::BrokenPipe.into())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    #[test]
    fn output_failure_shuts_down_the_supplied_service() {
        let mut host = host();
        host.output = Box::new(BrokenOutput);
        host.service.links.push(b"a link".as_slice().into());
        let now = host.clock.now().now;
        host.iterate(now, Wall::EPOCH);
        host.drain();
        assert!(host.service.stopped, "failed output must ask the supplied service to shut down");
        assert_eq!(host.exit(), Some(Exit::Code(1)));
    }
}
