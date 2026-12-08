//! Real private Box files and a scripted kernel/peer; no running Box or network listener.
use super::{
    FILE_PARENT, Frame, TOKEN_BYTES,
    box_session::{BoxFiles, Script},
    recovery, startup, w,
};
use crate::{
    arguments::{self, Class},
    bound::{Authorization, Binding, BoundDirectory},
    host::{Invocation, OneShot},
    start,
};
use skein_lib::Secret;
use skein_shell::Clock;
use std::{
    fs,
    os::unix::{
        ffi::OsStrExt,
        fs::{OpenOptionsExt, PermissionsExt},
    },
    path::PathBuf,
};
use temper_shell::{
    box_connect::Publisher,
    directories::{EnvironmentEntry, state_home},
};

pub struct Bound {
    pub files: BoxFiles,
    pub environment: Vec<EnvironmentEntry>,
    pub path: PathBuf,
}

impl Bound {
    pub fn live(party: u64) -> (Self, Publisher) {
        let (files, publication, lease) = BoxFiles::live();
        let state = files.data().with_file_name("state");
        let environment = vec![(b"XDG_STATE_HOME".as_slice().into(), state.as_os_str().as_bytes().into())];
        let binding = Binding::new(lease.data(), lease.deployment()).unwrap();
        let clock = Clock::new();
        let path = binding.path(&environment).unwrap();
        let checked = BoundDirectory::setup(binding, &environment, &clock).unwrap();
        checked.publish_authorization(&Authorization { party, bearer: Some(Secret::new(TOKEN_BYTES.into())) }).unwrap();
        (Self { files, environment, path }, publication)
    }

    pub fn classify(&self, class: Option<Class>) -> Result<Option<BoundDirectory>, String> {
        start::classify_directory(&self.path, state_home(&self.environment), class)
    }

    pub fn authorization(&self) -> Authorization {
        self.classify(None).unwrap().unwrap().authorization().unwrap().unwrap()
    }

    pub fn keep_requests(&self, bytes: &[u8]) {
        use std::io::Write;
        let path = self.path.join("box-store");
        fs::OpenOptions::new().create_new(true).write(true).mode(0o600).open(&path).unwrap().write_all(bytes).unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o600)).unwrap();
    }

    pub fn script<'a>(&self, words: &[&[u8]], mut frame: Frame) -> Script<'a> {
        let parsed = arguments::parse(words).unwrap();
        let file_parent = arguments::file_root(&parsed).map(|_| FILE_PARENT);
        if matches!(parsed, temper_client_tools::jig::call::Parsed::File { .. }) {
            frame.host = OneShot::new(
                Invocation { directory: Some(b"directory".as_slice().into()), parsed },
                startup(Some(skein_io::kernel::Fd::new(1)), file_parent),
            )
            .unwrap();
            frame.host.classify_after_decode(&self.path, state_home(&self.environment));
        } else {
            let directory = self.classify(None).unwrap().expect("fixture binding");
            frame.host = OneShot::for_box(
                Invocation { directory: None, parsed },
                startup(None, file_parent),
                Vec::new(),
                directory,
            )
            .unwrap();
        }
        // A virtual store file may not alias the checked root's real descriptor.
        frame.descriptor_base = 10_000;
        frame.next_socket = 20_000;
        // Use the ordinary chat authority document for replay/tool tests; set
        // only its owner-role fact, not a separately rendered `me` result.
        let mut me = recovery::chat_me();
        me.deployment_role = Some(w::HeldRole::Owner);
        let mut script = Script::new(frame);
        script.frame.box_me = Some(me);
        script.frame.store = fs::read(self.path.join("box-store")).ok().map(Vec::into_boxed_slice);
        script
    }

    pub fn script_for<'a>(&self, words: &[&[u8]]) -> Script<'a> {
        self.script(words, Frame::act(words))
    }

    pub fn lock(&self) -> fs::File {
        let lock = fs::File::open(&self.path).unwrap();
        lock.try_lock().expect("no preceding call lock");
        lock
    }

    pub fn replay<'a>(&self, words: &[&[u8]]) -> Script<'a> {
        let mut frame = Frame::act(words);
        frame.offers = Some(recovery::Offers::Chat);
        frame.answer_kept = Some(());
        frame.complete_acts = true;
        self.script(words, frame)
    }
}
