//! Live rows of one Work page, from the project's paced live tasks reader (temper/docs/design/client/pages/piece.md, 3).
use super::{Piece, Related, pages};
use crate::Limits;
use jig_client::{Client, contract as c};
use skein_lib::{Env, Queue};

impl Related {
    pub(super) fn sync_live(
        &mut self,
        task: &c::Task,
        env: &Env<Limits>,
        client: &Client,
        next: &mut u64,
        out: &mut Queue<pages::Request>,
    ) {
        if task.chip.details.phase == c::ChipPhase::Ended {
            if let Some(mut live) = self.live.take() {
                live.leave(out);
            }
            return;
        }
        if self.live.is_none() {
            self.live = Some(pages::tasks::Tasks::for_work(task.project, task.chip.task));
        }
        let live = self.live.as_mut().expect("piece has a live tasks reader");
        live.configure(env, client, next, out);
        live.select(Some(task), next, out);
    }
}

impl Piece {
    pub(in crate::pages) fn configure_live(
        &mut self,
        env: &Env<Limits>,
        client: &Client,
        next: &mut u64,
        out: &mut Queue<pages::Request>,
    ) {
        if let Some(task) = &self.document
            && let Some(related) = &mut self.related
        {
            related.sync_live(task, env, client, next, out);
        }
    }
}
