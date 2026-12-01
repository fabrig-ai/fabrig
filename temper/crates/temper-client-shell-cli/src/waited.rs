//! What a call waited for when the link's deadline passed (client/ctl/results.md, 3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Waited {
    Link,
    Stream,
    Read,
    Outcome,
    Again(Again),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Again {
    Busy,
    TableFull(jig_client::TableFull),
    NotReady,
    Lost,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Act {
    None,
    NotSent,
    Kept { named: bool },
    Once { named: bool },
}
pub(crate) fn waited(
    link: jig_client::Link,
    connected: bool,
    heard: bool,
    acting: bool,
    retry: Option<jig_client::Retry>,
) -> Waited {
    match link {
        jig_client::Link::Offline | jig_client::Link::SignedOut | jig_client::Link::OutOfDate => Waited::Link,
        jig_client::Link::Starting => {
            if !connected {
                Waited::Link
            } else if !heard {
                Waited::Stream
            } else {
                Waited::Read
            }
        }
        jig_client::Link::Live => {
            if acting {
                match retry {
                    Some(jig_client::Retry::Busy) => Waited::Again(Again::Busy),
                    Some(jig_client::Retry::TableFull(full)) => Waited::Again(Again::TableFull(full)),
                    Some(jig_client::Retry::NotReady) => Waited::Again(Again::NotReady),
                    Some(jig_client::Retry::Lost | jig_client::Retry::Undecodable) => Waited::Again(Again::Lost),
                    Some(jig_client::Retry::Full { .. }) | None => Waited::Outcome,
                }
            } else {
                Waited::Read
            }
        }
    }
}
pub(crate) fn line(address: &str, waited: Waited, act: Act) -> String {
    let suffix = match act {
        Act::None => "",
        Act::NotSent => "; it was not sent",
        Act::Kept { named: true } => "; it is kept, and the same --key may be tried again",
        Act::Kept { named: false } => "; it is kept, and the next call that sends tries it again",
        Act::Once { named: true } => "; it is not kept, and the same --key and file may be tried again",
        Act::Once { named: false } => "; it is not kept, and calling again is a new request",
    };
    let mut line = match waited {
        Waited::Link => format!("the link to the engine at {address} did not come up within 30 s"),
        Waited::Stream => {
            format!("the engine at {address} took the connection but its stream did not answer within 30 s")
        }
        Waited::Read => format!("the engine at {address} did not answer a read within 30 s"),
        Waited::Again(Again::Busy) => {
            format!("the engine at {address} last answered this act busy; no outcome within 30 s")
        }
        Waited::Again(Again::TableFull(full)) => return table_full_line(address, full, suffix),
        Waited::Again(Again::NotReady) => {
            format!("the engine at {address} last answered this act not ready; no outcome within 30 s")
        }
        Waited::Again(Again::Lost) => {
            format!("the last answer to this act from the engine at {address} was lost; no outcome within 30 s")
        }
        Waited::Outcome => format!("the engine at {address} gave no outcome for this act within 30 s"),
    };
    line.push_str(suffix);
    line
}

fn table_full_line(address: &str, full: jig_client::TableFull, suffix: &str) -> String {
    // Leave room for the reason and the retry advice even at the address bound.
    const LINE_BYTES: usize = 240; // client/ctl/results.md, section 3.
    const PREFIX: &str = "the engine at ";
    const SHELL_BYTES: usize = "temper ctl: \n".len();
    const CUT: &str = "…";
    let full = jig_client_protocol_link::translate::table_full_to_record(&full);
    let phrase = full.table.phrase();
    let figure = full.figure;
    let tail =
        format!(" last answered this act busy: {phrase} are full, at most {figure}; no outcome within 30 s{suffix}");
    let room = LINE_BYTES.saturating_sub(SHELL_BYTES + PREFIX.len() + tail.len());
    if address.len() <= room {
        format!("{PREFIX}{address}{tail}")
    } else {
        let end = address.floor_char_boundary(room.saturating_sub(CUT.len()));
        format!("{PREFIX}{}{CUT}{tail}", &address[..end])
    }
}
