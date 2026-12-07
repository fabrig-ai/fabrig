//! The checked Whiteboard screenplay (temper/docs/design/playground.md, 5).
use crate::{Refusal, forge, llm, read};
use alloc::boxed::Box;
use core::net::{IpAddr, Ipv4Addr, SocketAddr};
use jig_protocol_config::Path;
use skein_json::{Document, writer};
use skein_lib::Decimal;
use temper_engine_domain_forge_vocabulary::playground_story::{Seed, Story};

mod conversations;
mod model;
mod source;
#[cfg(test)]
mod tests;

#[expect(clippy::disallowed_macros, reason = "the composition carries the authored screenplay")]
const WHITEBOARD: &[u8] = include_bytes!("../stories/whiteboard.json");
// All cues in the authored story, counting both launch forms for each tour.
const SCRIPT_COUNT: u32 = 41;

const ROLE_PATH: &[u8] = b".temper/roles/triager.toml";
const CHARTER_PATH: &[u8] = b".temper/charters/triager.md";
#[expect(clippy::disallowed_macros, reason = "the composition carries the authored role file")]
const ROLE_FILE: &[u8] = include_bytes!("../stories/triager.toml");

#[derive(Debug)]
pub struct Screenplay {
    story: Story,
    forge: source::ForgeSource,
    repository: forge::Repository,
    arrival: Seed,
    scripts: Box<[u8]>,
}

/// Expand and admit both documents before offering the story to a composition.
pub fn load() -> Result<Screenplay, Refusal> {
    expand(WHITEBOARD)
}

fn expand(bytes: &[u8]) -> Result<Screenplay, Refusal> {
    let source = source::read(bytes)?;
    let scripts = model::expand(&source)?;
    llm::embedded_scripts(&scripts, &Path::root().member(b"whiteboard"), SCRIPT_COUNT)?;
    // Listener and token path belong to the host. Admit the repository now, too.
    let doc = forge_document(
        &source.story,
        &source.forge,
        SocketAddr::from((Ipv4Addr::LOCALHOST, 0)),
        b"/whiteboard/admin-token",
    )?;
    let repo = doc.repositories().first().expect("Whiteboard has one repository");
    source::check_ci(&source.pieces, repo.ci.as_ref())?;
    Ok(Screenplay {
        story: source.story,
        forge: source.forge,
        repository: repo.clone(),
        arrival: source.arrival,
        scripts,
    })
}

impl Screenplay {
    #[must_use]
    pub fn story(&self) -> &Story {
        &self.story
    }

    #[must_use]
    pub fn scripts(&self) -> &[u8] {
        &self.scripts
    }

    pub(crate) fn decode_scripts(&self, path: &Path) -> Result<llm::EmbeddedScripts, Refusal> {
        llm::embedded_scripts(self.scripts(), path, SCRIPT_COUNT)
    }

    #[must_use]
    pub fn arrival(&self) -> &Seed {
        &self.arrival
    }

    pub fn forge(&self, listen: SocketAddr, admin_token_path: &[u8]) -> Result<forge::Document, Refusal> {
        forge_document(&self.story, &self.forge, listen, admin_token_path)
    }
}

fn forge_document(
    story: &Story,
    seed: &source::ForgeSource,
    listen: SocketAddr,
    admin_token_path: &[u8],
) -> Result<forge::Document, Refusal> {
    let address = socket(listen)?;
    let (owner, name, landing) = story.repository();
    let path = Path::root().member(b"repositories").member(b"tree");
    let tree = match jig_protocol_config::read::list(&seed.document, seed.tree, forge::limits().limits.files) {
        Ok(tree) => tree,
        Err(why) => return Err(read::kind(&path, why)),
    };
    let words = temper_engine_service_stock::stock::TRIAGER_WORDS
        .strip_prefix(b"## shared\n\n")
        .expect("the stock Triager opens with a shared section");
    let charter = skein_lib::bytes::concat(&[b"+++\nsettings = \"standing-role\"\n+++\n", words]);
    let mut measure = writer::Encoder::measure(&LIMITS);
    write_forge(&mut measure, &address, admin_token_path, [owner, name, landing], seed, tree.as_slice(), &charter);
    let mut out = writer::Encoder::write(measured(measure)?, &LIMITS);
    write_forge(&mut out, &address, admin_token_path, [owner, name, landing], seed, tree.as_slice(), &charter);
    forge::Document::decode(&out.finish())
}

fn write_forge(
    out: &mut writer::Encoder,
    address: &[u8],
    admin_token_path: &[u8],
    [owner, name, landing]: [&[u8]; 3],
    seed: &source::ForgeSource,
    tree: &[u32],
    charter: &[u8],
) {
    out.object_start();
    out.key(b"listen");
    out.object_start();
    out.key(b"socket");
    out.string(address);
    out.object_end();
    out.key(b"admin_token");
    out.string(admin_token_path);
    out.key(b"owner");
    out.string(owner);
    out.key(b"repositories");
    out.array_start();
    out.object_start();
    out.key(b"name");
    out.string(name);
    out.key(b"landing");
    out.string(landing);
    out.key(b"tree");
    out.array_start();
    for &file in tree {
        value(&seed.document, file, out);
    }
    for (path, body) in [(ROLE_PATH, ROLE_FILE), (CHARTER_PATH, charter)] {
        out.object_start();
        out.key(b"path");
        out.string(path);
        out.key(b"content");
        out.string(body);
        out.object_end();
    }
    out.array_end();
    for (key, at) in [(b"issues".as_slice(), seed.issues), (b"ci", seed.ci)] {
        out.key(key);
        value(&seed.document, at, out);
    }
    out.object_end();
    out.array_end();
    out.object_end();
}

const LIMITS: writer::Limits = writer::Limits { depth: 32, length: crate::DOCUMENT_BYTES };

fn measured(measure: writer::Encoder) -> Result<u32, Refusal> {
    match measure.measured() {
        Ok(size) => Ok(size),
        Err(why) => Err(read::why(
            &Path::root(),
            match why {
                writer::Refusal::TooLong => b"expanded document past its byte bound",
                writer::Refusal::TooDeep => b"expanded document past its depth bound",
                writer::Refusal::Text => b"expanded document is not UTF-8",
                writer::Refusal::Number => b"invalid number in expanded document",
            },
        )),
    }
}

fn value(document: &Document, at: u32, out: &mut writer::Encoder) {
    use skein_json::Kind;
    for index in at..document.value_end(at).expect("screenplay member value") {
        let item = document.token(index).expect("screenplay value records");
        let text = document.text(item).expect("screenplay value text");
        match item.kind {
            Kind::ObjectStart => out.object_start(),
            Kind::ObjectEnd => out.object_end(),
            Kind::ArrayStart => out.array_start(),
            Kind::ArrayEnd => out.array_end(),
            Kind::Key => out.key(text),
            Kind::String => out.string(text),
            Kind::Number => out.number(text),
            Kind::True => out.boolean(true),
            Kind::False => out.boolean(false),
            Kind::Null => out.null(),
            Kind::Long => unreachable!("checked document retains whole records"),
        }
    }
}

fn socket(listen: SocketAddr) -> Result<Box<[u8]>, Refusal> {
    let path = Path::root().member(b"listen");
    if !listen.ip().is_loopback() {
        return Err(read::why(&path, b"must be a loopback socket address"));
    }
    if let SocketAddr::V6(v6) = listen
        && (v6.scope_id() != 0 || v6.flowinfo() != 0)
    {
        return Err(read::why(&path, b"scoped IPv6 peers are unsupported"));
    }
    let port = Decimal::of(u64::from(listen.port()));
    Ok(match listen.ip() {
        IpAddr::V4(ip) => {
            let [a, b, c, d] = ip.octets();
            let a = Decimal::of(u64::from(a));
            let b = Decimal::of(u64::from(b));
            let c = Decimal::of(u64::from(c));
            let d = Decimal::of(u64::from(d));
            read::joined(&[
                a.as_bytes(),
                b".",
                b.as_bytes(),
                b".",
                c.as_bytes(),
                b".",
                d.as_bytes(),
                b":",
                port.as_bytes(),
            ])
        }
        IpAddr::V6(_) => read::joined(&[b"[::1]:", port.as_bytes()]),
    })
}
