//! Method and route dispatch (protocol/client/wire.md, section 2).
use alloc::boxed::Box;
use jig_client_protocol_wire as w;
use jig_client_protocol_wire::Record as _;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Route {
    LinkAsk,
    ApprovalAsk,
    ApprovalRead,
    ApprovalDecide,
    ApprovalTake,
    Link,
    Service,
    SignOut,
    Authorize,
    Request,
    Read,
    Batch,
    Watch,
    Unwatch,
    Gone,
    Stream,
}
impl Route {
    pub(crate) fn renews(self) -> bool {
        match self {
            Self::LinkAsk
            | Self::ApprovalRead
            | Self::ApprovalDecide
            | Self::Authorize
            | Self::Request
            | Self::Read
            | Self::Batch
            | Self::Watch
            | Self::Unwatch => true,
            Self::ApprovalAsk
            | Self::ApprovalTake
            | Self::Link
            | Self::Service
            | Self::SignOut
            | Self::Gone
            | Self::Stream => false,
        }
    }
}
pub(crate) fn message(message: crate::Message) -> (Route, Box<[u8]>) {
    match message {
        crate::Message::LinkAsk(body) => (Route::LinkAsk, body),
        crate::Message::ApprovalAsk(body) => (Route::ApprovalAsk, body),
        crate::Message::ApprovalRead(body) => (Route::ApprovalRead, body),
        crate::Message::ApprovalDecide(body) => (Route::ApprovalDecide, body),
        crate::Message::SignInApproval(body) => (Route::ApprovalTake, body),
        crate::Message::Request(body) => (Route::Request, body),
        crate::Message::Batch(body) => (Route::Batch, body),
        crate::Message::Read(body) => (Route::Read, body),
        crate::Message::Watch(body) => (Route::Watch, body),
        crate::Message::Unwatch(body) => (Route::Unwatch, body),
        crate::Message::Gone(body) => (Route::Gone, body),
        crate::Message::SignInLink(body) => (Route::Link, body),
        crate::Message::SignInService(body) => (Route::Service, body),
        crate::Message::SignOut(body) => (Route::SignOut, body),
        crate::Message::Authorize(body) => (Route::Authorize, body),
    }
}
pub(crate) fn refused() -> Box<[u8]> {
    let answer = w::SignInAnswer::Refused;
    let mut out = skein_lib::Writer::new(skein_lib::length::usize_of(
        answer.measure(&w::CEILINGS).expect("bounded client response"),
    ));
    answer.write(&w::CEILINGS, &mut out).expect("refusal fits");
    out.finish()
}
pub(crate) fn signed_out() -> Box<[u8]> {
    let answer = w::KeyedAnswer::SignedOut;
    let mut out = skein_lib::Writer::new(skein_lib::length::usize_of(
        answer.measure(&w::CEILINGS).expect("bounded client response"),
    ));
    answer.write(&w::CEILINGS, &mut out).expect("signed out fits");
    out.finish()
}
pub(crate) fn signed_in(answer: w::SignedIn) -> Box<[u8]> {
    let answer = w::SignInAnswer::SignedIn(answer);
    let mut out = skein_lib::Writer::new(skein_lib::length::usize_of(
        answer.measure(&w::CEILINGS).expect("bounded client response"),
    ));
    answer.write(&w::CEILINGS, &mut out).expect("admitted sign-in");
    out.finish()
}

pub(crate) fn link_ask_answer(answer: w::LinkAskAnswer) -> Box<[u8]> {
    let mut out = skein_lib::Writer::new(skein_lib::length::usize_of(
        answer.measure(&w::CEILINGS).expect("bounded client response"),
    ));
    answer.write(&w::CEILINGS, &mut out).expect("measured link ask answer");
    out.finish()
}

pub(crate) fn approval_ask_answer(answer: w::ApprovalAskAnswer) -> Box<[u8]> {
    let mut out = skein_lib::Writer::new(skein_lib::length::usize_of(
        answer.measure(&w::CEILINGS).expect("bounded client response"),
    ));
    answer.write(&w::CEILINGS, &mut out).expect("measured approval answer");
    out.finish()
}

pub(crate) fn approval_state(answer: w::ApprovalState) -> Box<[u8]> {
    let mut out = skein_lib::Writer::new(skein_lib::length::usize_of(
        answer.measure(&w::CEILINGS).expect("bounded client response"),
    ));
    answer.write(&w::CEILINGS, &mut out).expect("measured approval answer");
    out.finish()
}

pub(crate) fn approval_decided(answer: w::ApprovalDecided) -> Box<[u8]> {
    let mut out = skein_lib::Writer::new(skein_lib::length::usize_of(
        answer.measure(&w::CEILINGS).expect("bounded client response"),
    ));
    answer.write(&w::CEILINGS, &mut out).expect("measured approval answer");
    out.finish()
}

pub(crate) fn approval_sign_in(answer: w::ApprovalSignInAnswer) -> Box<[u8]> {
    let mut out = skein_lib::Writer::new(skein_lib::length::usize_of(
        answer.measure(&w::CEILINGS).expect("bounded client response"),
    ));
    answer.write(&w::CEILINGS, &mut out).expect("measured approval answer");
    out.finish()
}

pub(crate) fn table_full(table: w::FullTable, figure: u32) -> Box<[u8]> {
    encoded(&w::KeyedAnswer::TableFull(w::TableFull { table, figure }))
}

pub(crate) fn busy() -> Box<[u8]> {
    let answer = w::KeyedAnswer::Busy;
    let mut out = skein_lib::Writer::new(1);
    answer.write(&w::CEILINGS, &mut out).expect("busy fits");
    out.finish()
}

pub(crate) fn read_none(why: jig_domain_core_vocabulary::reads::Why) -> Box<[u8]> {
    let answer = crate::translate::reads::none(why);
    let mut out = skein_lib::Writer::new(skein_lib::length::usize_of(
        answer.measure(&w::CEILINGS).expect("bounded client response"),
    ));
    answer.write(&w::CEILINGS, &mut out).expect("measured read refusal");
    out.finish()
}

pub(crate) fn open_answer(why: Option<jig_domain_core_vocabulary::WatchRefusal>) -> Box<[u8]> {
    let answer = match why {
        Some(why) => w::OpenAnswer::Refused(w::OpenAnswerRefused { why: crate::translate::watches::refused(why) }),
        None => w::OpenAnswer::Admitted,
    };
    let mut out = skein_lib::Writer::new(skein_lib::length::usize_of(
        answer.measure(&w::CEILINGS).expect("bounded client response"),
    ));
    answer.write(&w::CEILINGS, &mut out).expect("measured watch answer");
    out.finish()
}
pub(crate) fn close_answer(signed_out: bool) -> Box<[u8]> {
    let answer = if signed_out { w::CloseAnswer::SignedOut } else { w::CloseAnswer::Closed };
    let mut out = skein_lib::Writer::new(1);
    answer.write(&w::CEILINGS, &mut out).expect("close answer fits");
    out.finish()
}
pub(crate) fn unauthenticated(route: Route) -> Box<[u8]> {
    match route {
        Route::LinkAsk => link_ask_answer(w::LinkAskAnswer::SignedOut),
        Route::Read => read_none(jig_domain_core_vocabulary::reads::Why::SignedOut),
        Route::Watch => open_answer(Some(jig_domain_core_vocabulary::WatchRefusal::SignedOut)),
        Route::Unwatch => close_answer(true),
        Route::ApprovalAsk => approval_ask_answer(w::ApprovalAskAnswer::Refused),
        Route::ApprovalRead => approval_state(w::ApprovalState::SignedOut),
        Route::ApprovalDecide => approval_decided(w::ApprovalDecided::SignedOut),
        Route::ApprovalTake => approval_sign_in(w::ApprovalSignInAnswer::Unknown),
        Route::Batch | Route::Gone | Route::Stream => Box::new([]),
        Route::Link | Route::Service => refused(),
        Route::SignOut => sign_out_answer(),
        Route::Authorize => authorize_answer(w::AuthorizeAnswer::SignedOut),
        Route::Request => signed_out(),
    }
}

pub(crate) fn sign_out_answer() -> Box<[u8]> {
    let mut out = skein_lib::Writer::new(1);
    w::SignOutAnswer::SignedOut.write(&w::CEILINGS, &mut out).expect("signed out fits");
    out.finish()
}

pub(crate) fn not_ready() -> Box<[u8]> {
    let mut out = skein_lib::Writer::new(1);
    w::KeyedAnswer::NotReady.write(&w::CEILINGS, &mut out).expect("not ready fits");
    out.finish()
}

pub(crate) fn link_used() -> Box<[u8]> {
    sign_in_answer(w::SignInAnswer::LinkUsed)
}
pub(crate) fn link_expired() -> Box<[u8]> {
    sign_in_answer(w::SignInAnswer::LinkExpired)
}
pub(crate) fn link_unknown() -> Box<[u8]> {
    sign_in_answer(w::SignInAnswer::LinkUnknown)
}
pub(crate) fn sign_in_busy() -> Box<[u8]> {
    sign_in_answer(w::SignInAnswer::Busy)
}
pub(crate) fn sign_in_full(sign_ins: u32, earliest: u64, link_until: u64) -> Box<[u8]> {
    sign_in_answer(w::SignInAnswer::Full(w::SignInsFull { sign_ins, earliest, link_until }))
}
fn sign_in_answer(answer: w::SignInAnswer) -> Box<[u8]> {
    let mut out = skein_lib::Writer::new(skein_lib::length::usize_of(
        answer.measure(&w::CEILINGS).expect("bounded client response"),
    ));
    answer.write(&w::CEILINGS, &mut out).expect("measured sign-in answer");
    out.finish()
}
pub(crate) fn sign_in_not_ready() -> Box<[u8]> {
    let mut out = skein_lib::Writer::new(1);
    w::SignInAnswer::NotReady.write(&w::CEILINGS, &mut out).expect("not ready fits");
    out.finish()
}
pub(crate) fn sign_out_not_ready() -> Box<[u8]> {
    let mut out = skein_lib::Writer::new(1);
    w::SignOutAnswer::NotReady.write(&w::CEILINGS, &mut out).expect("not ready fits");
    out.finish()
}
pub(crate) fn stopped(route: Route) -> Option<Box<[u8]>> {
    match route {
        Route::LinkAsk => Some(link_ask_answer(w::LinkAskAnswer::NotReady)),
        Route::Link | Route::Service => Some(sign_in_not_ready()),
        Route::SignOut => Some(sign_out_not_ready()),
        Route::Authorize => Some(authorize_answer(w::AuthorizeAnswer::NotReady)),
        Route::Request => Some(not_ready()),
        Route::ApprovalAsk => Some(approval_ask_answer(w::ApprovalAskAnswer::NotReady)),
        Route::ApprovalRead => Some(approval_state(w::ApprovalState::NotReady)),
        Route::ApprovalDecide => Some(approval_decided(w::ApprovalDecided::NotReady)),
        Route::ApprovalTake => Some(approval_sign_in(w::ApprovalSignInAnswer::NotReady)),
        Route::Batch | Route::Read | Route::Watch | Route::Unwatch | Route::Gone | Route::Stream => None,
    }
}

/// A matching credential could not be checked with people just yet.
pub(crate) fn transient(route: Route, not_ready: bool) -> crate::Reply {
    if not_ready && let Some(answer) = stopped(route) {
        return crate::Reply::Record(answer);
    }
    let answer = match route {
        Route::LinkAsk => link_ask_answer(w::LinkAskAnswer::Busy),
        Route::ApprovalRead => approval_state(w::ApprovalState::Busy),
        Route::ApprovalDecide => approval_decided(w::ApprovalDecided::Busy),
        Route::Authorize => authorize_answer(w::AuthorizeAnswer::Busy),
        Route::Request => busy(),
        Route::Read => read_none(jig_domain_core_vocabulary::reads::Why::Busy),
        Route::Watch => open_answer(Some(jig_domain_core_vocabulary::WatchRefusal::Busy)),
        Route::SignOut => sign_out_not_ready(),
        Route::Unwatch | Route::Gone => return crate::Reply::Conflict,
        Route::Batch | Route::Stream | Route::Link | Route::Service | Route::ApprovalAsk | Route::ApprovalTake => {
            unreachable!("only authenticated exchanges with individual replies are checked")
        }
    };
    crate::Reply::Record(answer)
}

pub(crate) fn encoded(answer: &w::KeyedAnswer) -> Box<[u8]> {
    let mut writer = skein_lib::Writer::new(skein_lib::length::usize_of(
        answer.measure(&w::CEILINGS).expect("bounded client response"),
    ));
    answer.write(&w::CEILINGS, &mut writer).expect("measured answer");
    writer.finish()
}

pub(crate) fn encoded_read(answer: &w::ReadAnswer) -> Box<[u8]> {
    let mut writer = skein_lib::Writer::new(skein_lib::length::usize_of(
        answer.measure(&w::CEILINGS).expect("bounded client response"),
    ));
    answer.write(&w::CEILINGS, &mut writer).expect("measured answer");
    writer.finish()
}

pub(crate) fn encoded_open(answer: &w::OpenAnswer) -> Box<[u8]> {
    let mut writer = skein_lib::Writer::new(skein_lib::length::usize_of(
        answer.measure(&w::CEILINGS).expect("bounded client response"),
    ));
    answer.write(&w::CEILINGS, &mut writer).expect("measured answer");
    writer.finish()
}

pub(crate) fn authorize_answer(answer: w::AuthorizeAnswer) -> Box<[u8]> {
    let mut out = skein_lib::Writer::new(skein_lib::length::usize_of(
        answer.measure(&w::CEILINGS).expect("bounded client response"),
    ));
    answer.write(&w::CEILINGS, &mut out).expect("measured authorization answer");
    out.finish()
}
