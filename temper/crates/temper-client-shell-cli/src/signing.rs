//! A private native shell adopts its own parent while DIRECTORY keeps the lock.
use crate::{directory, host::CallStartup};
use jig_client_shell_native::Shell;
use skein_io::kernel::{Complete, Done, Fd, Op, OpenHow, Submit};
use skein_lib::{Duration, Queue, Secret, Time, Token};
use temper_client_domain_forge::sign_in::{LINK_PAGE, read_service_link};
pub(crate) const FIRST: Duration = Duration::from_millis(100);
const MOST: Duration = Duration::from_secs(2);
const OPEN: Token = Token::new(1 << 59);
#[derive(PartialEq, Eq)]
pub(crate) enum Credential {
    New,
    Writing,
    Kept,
}
pub(crate) struct Signing {
    pub(crate) shell: Option<Shell>,
    pub(crate) with: Option<Secret>,
    pub(crate) service: Option<()>,
    pub(crate) link: Option<Secret>,
    pub(crate) held: Option<Secret>,
    pub(crate) retry: Option<Time>,
    pub(crate) last: Option<jig_client::NotSignedIn>,
    backoff: Duration,
    pub(crate) address: Option<Box<[u8]>>,
    pub(crate) credential: Credential,
    pub(crate) printed: Option<Box<[u8]>>,
    pub(crate) error: bool,
    pub(crate) exchange: Option<Token>,
    pub(crate) opening: bool,
    closing: bool,
    startup: CallStartup,
}
impl Signing {
    pub(crate) fn held(
        engine: skein_io::Addr,
        parent: Fd,
        leaf: Box<[u8]>,
        startup: CallStartup,
        out: &mut Queue<Submit>,
        connections: jig_client_shell_native::Limits,
        io: skein_io::Limits,
    ) -> Self {
        out.push(Submit {
            op: OPEN,
            kind: Op::Open { root: parent, path: b".".as_slice().into(), how: OpenHow::ReadNoFollow },
        });
        Self { opening: true, ..Self::transport(engine, leaf, startup, connections, io) }
    }

    pub(crate) fn for_box(
        engine: skein_io::Addr,
        directory: &crate::bound::BoundDirectory,
        startup: CallStartup,
        connections: jig_client_shell_native::Limits,
        io: skein_io::Limits,
    ) -> Result<Self, String> {
        let mut signing = Self::transport(engine, Box::new([]), startup, connections, io);
        directory.adopt_store(signing.shell.as_mut().expect("new native shell"), startup.seed)?;
        Ok(signing)
    }

    fn transport(
        engine: skein_io::Addr,
        leaf: Box<[u8]>,
        startup: CallStartup,
        connections: jig_client_shell_native::Limits,
        io: skein_io::Limits,
    ) -> Self {
        Self {
            shell: Some(Shell::new(jig_client_shell_native::Settings {
                mapping: jig_client_protocol_http::Mapping::with_page(b"/jig", LINK_PAGE).expect("temper mapping"),
                engine: jig_client_shell_native::Engine::Plain(engine),
                directory: leaf,
                limits: connections,
                io,
            })),
            with: None,
            service: None,
            link: None,
            held: None,
            retry: None,
            last: None,
            backoff: FIRST,
            address: None,
            credential: Credential::Kept,
            printed: None,
            error: false,
            exchange: None,
            opening: false,
            closing: false,
            startup,
        }
    }
    pub(crate) fn new(
        bytes: &[u8],
        parent: Fd,
        leaf: Box<[u8]>,
        startup: CallStartup,
        out: &mut Queue<Submit>,
        connections: jig_client_shell_native::Limits,
        io: skein_io::Limits,
    ) -> Result<Self, &'static [u8]> {
        if let Some(link) = read_service_link(bytes) {
            let address = skein_lib::bytes::concat(&[&link.address, b"\n"]);
            let engine = directory::address(&address)?;
            let signing = Self::held(engine, parent, leaf, startup, out, connections, io);
            return Ok(signing.with_service(address, link.credential));
        }
        let bytes = bytes.strip_suffix(b"\n").unwrap_or(bytes);
        if bytes.is_empty() {
            return Err(b"sign-in: stdin held no link; give the box's sign-in link on stdin: temper ctl DIR sign-in -");
        }
        let mapping = jig_client_protocol_http::Mapping::with_page(b"/jig", LINK_PAGE).expect("temper mapping");
        let parsed = jig_client_protocol_http::printed(&mapping, bytes)
            .map_err(|_| b"the sign-in link was refused".as_slice())?;
        let mut address = b"http://".to_vec();
        address.extend_from_slice(&parsed.host);
        address.push(b'\n');
        let engine = directory::address(&address)?;
        let mut shell = Shell::new(jig_client_shell_native::Settings {
            mapping,
            engine: jig_client_shell_native::Engine::Plain(engine),
            directory: leaf,
            limits: connections,
            io,
        });
        let with = shell.sign_in(bytes).map_err(|_| b"the sign-in link was refused".as_slice())?;
        out.push(Submit {
            op: OPEN,
            kind: Op::Open { root: parent, path: b".".as_slice().into(), how: OpenHow::ReadNoFollow },
        });
        Ok(Self {
            shell: Some(shell),
            link: Some(with.clone()),
            with: Some(with),
            service: None,
            held: None,
            retry: None,
            last: None,
            backoff: FIRST,
            address: Some(address.into_boxed_slice()),
            credential: Credential::New,
            printed: None,
            error: false,
            exchange: None,
            opening: true,
            closing: false,
            startup,
        })
    }
    // client/ctl/README.md, 7: one address line followed by the 40 credential bytes.
    pub(crate) fn service(
        bytes: &[u8],
        parent: Fd,
        leaf: Box<[u8]>,
        startup: CallStartup,
        out: &mut Queue<Submit>,
        connections: jig_client_shell_native::Limits,
        io: skein_io::Limits,
    ) -> Result<Self, &'static [u8]> {
        let end = bytes
            .iter()
            .position(|byte| *byte == b'\n')
            .ok_or(b"service file is not in party make's form".as_slice())?;
        let (address, credential) = bytes.split_at(end + 1);
        if credential.len() != 40 {
            return Err(b"service file is not in party make's form");
        }
        let engine = directory::address(address)?;
        let signing = Self::held(engine, parent, leaf, startup, out, connections, io);
        Ok(signing.with_service(address.into(), Secret::new(credential.into())))
    }
    fn with_service(mut self, address: Box<[u8]>, credential: Secret) -> Self {
        self.with = Some(credential.clone());
        self.link = Some(credential);
        self.service = Some(());
        self.address = Some(address);
        self.credential = Credential::New;
        self
    }
    pub(crate) fn complete(&mut self, complete: Complete) {
        if complete.op != OPEN {
            self.shell.as_mut().expect("native shell").completions().push(complete);
            return;
        }
        self.opening = false;
        if let Ok(Done::Fd(fd)) = complete.result {
            let shell = self.shell.as_mut().expect("native shell");
            shell.adopt(fd, self.startup.user, self.startup.seed);
            if self.closing {
                shell.close();
            }
        } else {
            self.shell = None;
            self.error = true;
        }
    }
    pub(crate) fn again(&mut self, now: Time, until: Time) {
        self.retry = Some(again(now, until, &mut self.backoff));
    }
    pub(crate) fn close(&mut self) {
        self.link = None;
        self.retry = None;
        self.closing = true;
        if !self.opening
            && let Some(shell) = &mut self.shell
        {
            shell.close();
        }
    }
    pub(crate) fn is_empty(&self) -> bool {
        !self.opening && self.shell.as_ref().is_none_or(Shell::is_empty)
    }
}

/// The call retries after 100 ms, doubling to 2 s, never past its deadline.
pub(crate) fn again(now: Time, until: Time, backoff: &mut Duration) -> Time {
    let at = now.saturating_add(*backoff).min(until);
    *backoff = backoff.saturating_mul(2).min(MOST);
    at
}
