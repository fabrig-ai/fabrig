//! A page of the accounts walk: issued names, then the counter, then the live accounts.
#![expect(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "tests build fixtures and compare pages with vectors"
)]
use super::{Failure, Limits, Loads, Request, begin, loaded};
use crate::{CoreRange, Key, Range, Record};
use jig_domain_core::accounts::{Holder, Key as AccountKey, Stored};
use skein_lib::{Queue, Token};

const WAITER: Token = Token::new(104);
const LOGIN: &[u8] = b"login";
const PAGE: u32 = 2;

const LIMITS: Limits =
    Limits { read_bytes: 65_536, loads: 2, rows: PAGE, bytes: 16_384, reply_bytes: 16_384, transcript_bytes: 8_192 };

fn key(key: AccountKey) -> Key {
    Key::Core(jig_domain_core::Key::Accounts(key))
}

fn record(row: Stored) -> Record {
    Record::Core(jig_domain_core::Record::Accounts(row))
}

fn issued(number: u32) -> Stored {
    Stored::Issued { number, holder: Holder::Party(1), name: LOGIN.into(), signed_out: false }
}

fn account(number: u32) -> Stored {
    Stored::Account {
        list: None,
        number,
        provider: 2,
        holder: Holder::Party(1),
        place: 0,
        uses: None,
        subject: Box::new([]),
        display: Box::new([]),
    }
}

/// The waiter's terminal when the store answers a page after `after` with `rows` and `next`.
fn answer(after: Option<AccountKey>, rows: Vec<Stored>, next: Option<AccountKey>) -> Option<Request> {
    let mut loads = Loads::new(&LIMITS);
    // Each loads entry point emits at most one request or terminal.
    let mut out = Queue::with_capacity(1);
    let range = Range::Core(CoreRange::Accounts);
    let owner = begin(&mut loads, WAITER, range, after.map(key), PAGE, &mut out).expect("load admitted");
    drop(out.pop().expect("store request"));
    loaded(&mut loads, owner, rows.into_iter().map(record).collect(), next.map(key), &mut out);
    out.pop()
}

fn kept(rows: Vec<Stored>, next: Option<AccountKey>) -> Request {
    Request::Loaded { waiter: WAITER, rows: rows.into_iter().map(record).collect(), next: next.map(key), cut: None }
}

#[test]
fn an_accounts_page_walks_issued_names_then_the_counter_then_accounts() {
    // (what, the cursor the page follows, its rows, its continuation, the terminal)
    let cases = [
        (
            "the counter follows an issued page's cursor and is not skipped",
            Some(AccountKey::Issued { number: 1 }),
            vec![Stored::Next { number: 4 }],
            Some(AccountKey::Next),
            kept(vec![Stored::Next { number: 4 }], Some(AccountKey::Next)),
        ),
        (
            "the first account follows the counter's cursor",
            Some(AccountKey::Next),
            vec![account(0)],
            None,
            kept(vec![account(0)], None),
        ),
        (
            "an issued name and the counter share a page",
            None,
            vec![issued(1), Stored::Next { number: 4 }],
            None,
            kept(vec![issued(1), Stored::Next { number: 4 }], None),
        ),
    ];
    for (what, after, rows, next, expected) in cases {
        assert_eq!(answer(after, rows, next), Some(expected), "{what}");
    }
}

#[test]
fn an_accounts_page_refuses_a_repeated_or_backward_row_in_order() {
    let order = Some(Request::Unloaded { waiter: WAITER, failure: Failure::Order });
    // (what, the cursor the page follows, its rows)
    let cases = [
        ("a repeated issued name", None, vec![issued(1), issued(1)]),
        ("an issued name before its cursor", Some(AccountKey::Issued { number: 2 }), vec![issued(1)]),
        ("an account before its cursor", Some(AccountKey::Account { number: 3 }), vec![account(0)]),
        ("an issued name after the counter's cursor", Some(AccountKey::Next), vec![issued(1)]),
        ("an issued name after the counter", None, vec![Stored::Next { number: 4 }, issued(1)]),
    ];
    for (what, after, rows) in cases {
        assert_eq!(answer(after, rows, None), order, "{what}");
    }
}
