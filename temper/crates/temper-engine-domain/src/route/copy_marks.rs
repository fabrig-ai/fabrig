//! Route copy watch invalidations (temper/docs/design/domain/copies/following.md, 7).
use super::{Domain, forge, forge_route, store};
use skein_lib::List;
use temper_engine_domain_translate::copy_marks::{self, Mark, Memory};

pub(super) fn restored(domain: &mut Domain) {
    domain.copy_marks = Memory::restored(domain.tasks(), &domain.forge);
}

pub(super) fn core_write(domain: &mut Domain, write: &store::Write) {
    let marks = domain.copy_marks.core_write(&domain.engine.core().tasks, &domain.forge, write);
    emit_all(domain, &marks);
}

pub(super) fn forge_saved(domain: &mut Domain, record: &forge::Stored) {
    let marks = copy_marks::forge_saved(domain.tasks(), &domain.forge, record);
    emit_all(domain, &marks);
}

pub(super) fn forge_erased(domain: &mut Domain, key: &forge::Key) {
    let marks = copy_marks::forge_erased(domain.tasks(), &domain.forge, key);
    emit_all(domain, &marks);
}

pub(super) fn work_changed(domain: &mut Domain, chat: u64) {
    if let Some(mark) = copy_marks::work_changed(domain.tasks(), &domain.forge, chat) {
        emit(domain, mark);
    }
}

fn emit_all(domain: &mut Domain, marks: &List<Mark>) {
    for mark in marks {
        emit(domain, *mark);
    }
}

fn emit(domain: &mut Domain, mark: Mark) {
    match mark {
        Mark::Copy(chat) => forge_route::marked(domain, &[forge::copy_subject(chat)]),
        Mark::CopyAndOffers(chat) => forge_route::marked(domain, &[forge::copy_subject(chat), forge::OFFERS_SUBJECT]),
    }
}
