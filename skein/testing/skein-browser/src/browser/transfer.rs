//! Choosers and in-memory file transfers (skein/docs/design/testing/browser-operations.md, 1).

use alloc::boxed::Box;
use skein_lib::{Env, List, Token};

use super::{
    Browser, Limits, OpKind, Operation, Params, PendingKind, Phase, Step, encode, field_u64, opt_text, protocol_detail,
    result_object,
};
use crate::boundary::{Node, Refusal, Trouble, Upload};
use crate::upload::{Action, Files};
use crate::wire::decode::Value;

const RESOLVE: &[u8] = b"DOM.resolveNode";
const CALL: &[u8] = b"Runtime.callFunctionOn";

#[derive(Debug)]
enum Stage {
    Resolve { action: Action, files: Files },
    Dispatch(Box<[u8]>),
}

/// The CDP work of a drop or paste, or the response to an already armed chooser.
#[derive(Debug)]
pub(super) struct Pending {
    pub(super) page: Token,
    op: Option<Token>,
    stage: Stage,
}

pub(super) fn command_limit(env: &Env<Limits>) -> u32 {
    env.limits.message.min(env.limits.command)
}

fn fits(id: u64, session: Option<&[u8]>, args: &Params<'_>, limit: u32) -> bool {
    const EMPTY: &[u8] = b"{}";
    let (Some(params), Ok(frame)) = (args.measured(limit), encode::command(id, CALL, session, EMPTY, limit)) else {
        return false;
    };
    let envelope = frame.len().checked_sub(EMPTY.len().saturating_add(1)).expect("frame includes params and NUL");
    envelope.saturating_add(skein_lib::usize_of(params)) <= skein_lib::usize_of(limit)
}

impl Browser {
    fn prepare_files(
        &mut self,
        env: &Env<Limits>,
        page: Token,
        op: Token,
        action: Action,
        files: List<Upload>,
    ) -> Option<Files> {
        if !self.admit_op(env, page, op, OpKind::FileInput(None)) {
            return None;
        }
        let limit = command_limit(env);
        let files = match Files::prepare(files, limit) {
            Ok(files) => files,
            Err(Refusal::Protocol) => {
                self.finish_protocol(op, protocol_detail(CALL, b"file metadata is not UTF-8", env.limits.text));
                return None;
            }
            Err(why) => {
                self.finish_refused(op, why);
                return None;
            }
        };
        // The resolved object id is not known at admission. Dispatch also checks the complete frame.
        let session = self.page(page).expect("admitted operation's page").session.as_deref();
        let args = Params::GiveFiles { object: b"", action, files: &files };
        if !fits(self.next_id, session, &args, limit) {
            self.finish_refused(op, Refusal::Limit);
            return None;
        }
        Some(files)
    }

    pub(super) fn arm_chooser(&mut self, env: &Env<Limits>, page: Token, op: Token, files: List<Upload>) {
        if let Some(files) = self.prepare_files(env, page, op, Action::Choose, files) {
            if let Some(state) = self.page_mut(page) {
                state.chooser = Some(files);
            }
            self.finish_done(op);
        }
    }

    pub(super) fn drop_files(&mut self, env: &Env<Limits>, page: Token, op: Token, node: Node, files: List<Upload>) {
        if let Some(files) = self.prepare_files(env, page, op, Action::Drop { x: 0, y: 0 }, files)
            && let Some(state) = self.op_mut(op)
        {
            state.kind = OpKind::Pointer { node, point: None, at: None, hit: None, drop: Some(files) };
            self.issue_step(env, op, b"DOM.scrollIntoViewIfNeeded", &Params::Backend(node), Step::Scroll);
        }
    }

    pub(super) fn pointer_hit(&mut self, env: &Env<Limits>, op: Token, hit: Node) {
        let Some(Operation { page, kind: OpKind::Pointer { drop, at, .. }, .. }) = self.op_mut(op) else { return };
        if let (Some((x, y)), Some(files)) = (*at, drop.take()) {
            let page = *page;
            self.resolve_transfer(
                env,
                hit,
                Pending { page, op: Some(op), stage: Stage::Resolve { action: Action::Drop { x, y }, files } },
            );
        } else {
            self.mouse(env, op, Step::MouseMove);
        }
    }

    pub(super) fn paste_files(&mut self, env: &Env<Limits>, page: Token, op: Token, node: Node, files: List<Upload>) {
        if let Some(files) = self.prepare_files(env, page, op, Action::Paste, files)
            && let Some(state) = self.op_mut(op)
        {
            state.kind = OpKind::FileInput(Some(files));
            self.issue_step(env, op, b"DOM.focus", &Params::Backend(node), Step::PasteFocus(node));
        }
    }

    pub(super) fn focused_paste(&mut self, env: &Env<Limits>, op: Token, node: Node) {
        if let Some(Operation { page, kind: OpKind::FileInput(files), .. }) = self.op_mut(op)
            && let Some(files) = files.take()
        {
            let page = *page;
            self.resolve_transfer(
                env,
                node,
                Pending { page, op: Some(op), stage: Stage::Resolve { action: Action::Paste, files } },
            );
        }
    }

    pub(super) fn chooser_opened(&mut self, env: &Env<Limits>, page: Token, params: Option<Value<'_>>) {
        if self.phase != Phase::Ready {
            return;
        }
        let Some(state) = self.page_mut(page) else { return };
        let Some(files) = state.chooser.take() else {
            self.chooser_trouble(env, page, b"opened without files armed");
            return;
        };
        let node = match params {
            Some(params) => field_u64(params, b"backendNodeId"),
            None => None,
        };
        let Some(node) = node else {
            self.chooser_trouble(env, page, b"opened without a backend node");
            return;
        };
        self.resolve_transfer(
            env,
            node,
            Pending { page, op: None, stage: Stage::Resolve { action: Action::Choose, files } },
        );
    }

    fn resolve_transfer(&mut self, env: &Env<Limits>, node: Node, transfer: Pending) {
        let Pending { page, op, .. } = transfer;
        if !self.queue_page(env, page, RESOLVE, &Params::Backend(node), PendingKind::Transfer(Box::new(transfer))) {
            self.refuse_transfer(env, page, op, Refusal::Limit, RESOLVE, b"past the command limit");
        }
    }

    pub(super) fn transfer_reply(&mut self, env: &Env<Limits>, transfer: Pending, result: Value<'_>) {
        let Pending { page, op, stage } = transfer;
        match stage {
            Stage::Resolve { action, files } => {
                let Some(object) = result_object(result) else {
                    self.refuse_transfer(env, page, op, Refusal::Protocol, RESOLVE, b"missing object id");
                    return;
                };
                let args = Params::GiveFiles { object: &object, action, files: &files };
                let dispatch = Pending { page, op, stage: Stage::Dispatch(object.clone()) };
                if !self.queue_page(env, page, CALL, &args, PendingKind::Transfer(Box::new(dispatch))) {
                    self.release_transfer(env, page, &object);
                    self.refuse_transfer(env, page, op, Refusal::Limit, CALL, b"past the command limit");
                }
            }
            Stage::Dispatch(object) => {
                self.release_transfer(env, page, &object);
                if let Some(exception) = result.get(b"exceptionDetails") {
                    let text = opt_text(exception.get(b"text")).unwrap_or_default();
                    self.refuse_transfer(env, page, op, Refusal::Protocol, CALL, &text);
                } else if let Some(op) = op {
                    self.finish_done(op);
                }
            }
        }
    }

    pub(super) fn transfer_failed(&mut self, env: &Env<Limits>, transfer: &Pending, why: Refusal, message: &[u8]) {
        let method = match &transfer.stage {
            Stage::Resolve { .. } => RESOLVE,
            Stage::Dispatch(object) => {
                self.release_transfer(env, transfer.page, object);
                CALL
            }
        };
        self.refuse_transfer(env, transfer.page, transfer.op, why, method, message);
    }

    fn release_transfer(&mut self, env: &Env<Limits>, page: Token, object: &[u8]) {
        self.queue_page(env, page, b"Runtime.releaseObject", &Params::Object(object), PendingKind::Release);
    }

    fn refuse_transfer(
        &mut self,
        env: &Env<Limits>,
        page: Token,
        op: Option<Token>,
        why: Refusal,
        method: &[u8],
        message: &[u8],
    ) {
        if let Some(op) = op {
            if why == Refusal::Protocol {
                self.finish_protocol(op, protocol_detail(method, message, env.limits.text));
            } else {
                self.finish_refused(op, why);
            }
        } else {
            self.chooser_trouble(env, page, &protocol_detail(method, message, env.limits.text));
        }
    }

    fn chooser_trouble(&mut self, env: &Env<Limits>, page: Token, message: &[u8]) {
        self.trouble(
            page,
            Trouble::FileChooser,
            protocol_detail(b"file chooser", message, env.limits.text),
            Box::default(),
            env.limits.text,
        );
    }
}
