//! The external agent's skill (temper/docs/design/protocol/documentation.md, 4.1).
use alloc::boxed::Box;
use skein_lib::{Overflow, Writer};

const MAX_BYTES: usize = 12_288;
const FRONT: &[u8] = b"---\nname: temper\ndescription: Work in a temper deployment for the person through temper ctl. Use this skill to read what the deployment holds, ask, answer, decide, and wait there.\n---\n";
const HEAD: &[u8] = b"Run the same `temper ctl skill` command after an upgrade to write this file again.\n\n\
DIR is the person's private directory for this deployment. The person names it and\n\
signs it in. Never choose, create or sign in a DIR yourself. Keep credentials in\n\
files. Never print or copy DIR's token, a sign-in link or a service credential file,\n\
or pass any of them as an argument. The engine's address must be on loopback where\n\
ctl runs.\n\n\
```sh\n\
temper ctl DIR me\n\
temper ctl help\n\
```\n\n\
Read `temper ctl help GROUP [VERB]` for a group's tools or a tool's arguments,\n\
and `temper help NAME` or `temper help --search WORDS` for the other pages.\n\n";

/// The skill for this release, including the compiled ctl page without changes.
#[must_use]
pub fn text(version: &str, commit: &str) -> Box<[u8]> {
    let page = crate::find(b"ctl").expect("compiled ctl page");
    let mut measured = Writer::measure(MAX_BYTES);
    write(version, commit, page.text, &mut measured).expect("release and ctl page fit the skill");
    let mut exact = Writer::new(measured.written());
    write(version, commit, page.text, &mut exact).expect("skill fits its measured length");
    exact.finish()
}

fn write(version: &str, commit: &str, page: &str, out: &mut Writer) -> Result<(), Overflow> {
    out.put(FRONT)?;
    out.put(b"Written by temper ")?;
    out.put(version.as_bytes())?;
    out.put(b" (")?;
    out.put(commit.as_bytes())?;
    out.put(b"). ")?;
    out.put(HEAD)?;
    out.put(page.as_bytes())
}
