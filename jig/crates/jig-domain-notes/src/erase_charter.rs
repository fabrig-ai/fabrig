//! A charter's goal scopes, one page and one decision at a time
//! (jig/docs/design/domain/engine/briefs.md, 2.3).

use skein_lib::{List, Queue, Token};

use crate::{CharterRefusal, Domain, Erased, Key, Range, Record, Request, Rows, Scope};

#[derive(Hash, Debug)]
pub(crate) struct Erasing {
    owner: Token,
    charter: u32,
    after: Option<Key>,
    load_owner: Token,
    page: Option<List<Key>>,
    last_erased: Option<Scope>,
    erased: Erased,
}

pub(crate) fn start(domain: &mut Domain, owner: Token, charter: u32, out: &mut Queue<Request>) {
    let erased = Erased { scopes: 0, notes: 0 };
    if domain.busy() {
        out.push(Request::CharterFinished { owner, erased, result: Err(CharterRefusal::Busy) });
        return;
    }
    let load_owner = domain.next_load_token();
    let erasing = Erasing { owner, charter, after: None, load_owner, page: None, last_erased: None, erased };
    ask(&erasing, out);
    domain.erasing = Some(erasing);
}

pub(crate) fn loaded(domain: &mut Domain, owner: Token, rows: Rows, out: &mut Queue<Request>) {
    let mut erasing = domain.erasing.take().expect("charter walk awaits a page");
    assert!(erasing.load_owner == owner && erasing.page.is_none(), "one terminal per page load");
    if rows.records.is_empty() {
        erasing.finish(Ok(()), out);
        return;
    }
    let Some((page, scopes)) = keys(rows, erasing.after.as_ref()) else {
        erasing.finish(Err(CharterRefusal::InvalidPage), out);
        return;
    };
    erasing.page = Some(page);
    out.push(Request::CheckCharter { owner, charter: erasing.charter, scopes });
    domain.erasing = Some(erasing);
}

fn keys(rows: Rows, after: Option<&Key>) -> Option<(List<Key>, List<Scope>)> {
    let mut page = List::with_capacity(rows.records.len());
    let mut scopes = List::with_capacity(rows.records.len());
    for record in rows.records.into_boxed() {
        let line = match record {
            Record::Line(line) => line,
            Record::Entry(_) => return None,
        };
        match &line.scope {
            Scope::Goal { .. } => {}
            Scope::Deployment | Scope::Project { .. } | Scope::Resources { .. } | Scope::Party { .. } => return None,
        }
        if scopes.as_slice().last() != Some(&line.scope) {
            scopes.push(line.scope.clone()).expect("at most one scope per line");
        }
        let key = Key::Line { scope: line.scope, name: line.name };
        if let Some(previous) = page.as_slice().last().or(after)
            && previous >= &key
        {
            return None;
        }
        page.push(key).expect("one key per line");
    }
    Some((page, scopes))
}

pub(crate) fn matched(domain: &mut Domain, owner: Token, scopes: List<Scope>, out: &mut Queue<Request>) {
    let mut erasing = domain.erasing.take().expect("charter walk awaits executor checks");
    assert!(erasing.load_owner == owner, "executor checks answer their own page");
    let page = erasing.page.take().expect("executors checked for one page");
    for key in page.into_boxed() {
        let (scope, name) = match &key {
            Key::Line { scope, name } => (scope, name),
            Key::Entry { .. } => unreachable!("page contains only goal lines"),
        };
        if scopes.as_slice().binary_search(scope).is_ok() {
            if erasing.last_erased.as_ref() != Some(scope) {
                domain.invalidate(scope);
                erasing.erased.scopes = erasing.erased.scopes.checked_add(1).expect("one scope per task");
                erasing.last_erased = Some(scope.clone());
            }
            erasing.erased.notes = erasing.erased.notes.checked_add(1).expect("one erasure per note name");
            out.push(Request::Erase { key: Key::Entry { name: *name } });
            out.push(Request::Erase { key: key.clone() });
        }
        erasing.after = Some(key);
    }
    erasing.load_owner = domain.next_load_token();
    ask(&erasing, out);
    domain.erasing = Some(erasing);
}

pub(crate) fn failed(domain: &mut Domain, owner: Token, out: &mut Queue<Request>) {
    let erasing = domain.erasing.take().expect("a failed load belongs to a charter walk");
    assert!(erasing.load_owner == owner, "the failure answers its own page or executor check");
    erasing.finish(Err(CharterRefusal::LoadFailed), out);
}

fn ask(erasing: &Erasing, out: &mut Queue<Request>) {
    out.push(Request::Load { owner: erasing.load_owner, range: Range::Goals { after: erasing.after.clone() } });
}

impl Erasing {
    fn finish(self, result: Result<(), CharterRefusal>, out: &mut Queue<Request>) {
        out.push(Request::CharterFinished { owner: self.owner, erased: self.erased, result });
    }
}
