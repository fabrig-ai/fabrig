//! The browser's picker and document-wide drop and paste (skein/docs/design/ui/web/effects.md, section 2).
use super::{Batch, Bound, File, Gesture, Picker, Read, Report, Source};
use crate::inbox::Inbox;
use std::rc::Rc;
use wasm_bindgen::{JsCast, JsValue, closure::Closure};
use web_sys::{ClipboardEvent, DataTransfer, DragEvent, Event, EventTarget, FileList, HtmlInputElement};

pub struct Files<R> {
    delivery: Rc<Delivery<R>>,
    picker: Rc<Picker>,
    input: HtmlInputElement,
}

struct Delivery<R> {
    inbox: Rc<Inbox<R>>,
    wrap: fn(Report) -> R,
}

impl<R: 'static> Files<R> {
    /// Installs the picker and the document's drop and paste listeners for the page's life.
    #[must_use]
    pub fn new(inbox: Rc<Inbox<R>>, wrap: fn(Report) -> R, bound: Bound) -> Self {
        let document = web_sys::window().expect("browser window").document().expect("browser document");
        let delivery = Rc::new(Delivery { inbox, wrap });
        let input: HtmlInputElement = document.create_element("input").expect("file input").unchecked_into();
        input.set_type("file");
        input.set_hidden(true);
        document.body().expect("document body").append_child(&input).expect("picker outside the app's tree");

        let picker = Rc::new(Picker::default());
        listen(input.as_ref(), "change", {
            let (delivery, picker, input) = (Rc::clone(&delivery), Rc::clone(&picker), input.clone());
            move |_: Event| {
                if let Some(pick) = picker.take() {
                    let batch = snapshot(Source::Pick(pick.token), input.files().as_ref(), pick.bound);
                    // A later pick can choose the same file and still produce a change.
                    input.set_value("");
                    read(Rc::clone(&delivery), batch);
                }
            }
        });
        listen(input.as_ref(), "cancel", {
            let (delivery, picker) = (Rc::clone(&delivery), Rc::clone(&picker));
            move |_: Event| {
                if let Some(report) = picker.cancel() {
                    delivery.raise(report);
                }
            }
        });
        listen(document.as_ref(), "dragover", move |event: DragEvent| {
            if let Some(transfer) = event.data_transfer().filter(|transfer| takes(Gesture::Drop, transfer)) {
                event.prevent_default();
                transfer.set_drop_effect("copy");
            }
        });
        listen(document.as_ref(), "drop", {
            let delivery = Rc::clone(&delivery);
            move |event: DragEvent| {
                if let Some(transfer) = event.data_transfer().filter(|transfer| takes(Gesture::Drop, transfer)) {
                    event.prevent_default();
                    let batch = snapshot(Source::Gesture(Gesture::Drop), transfer.files().as_ref(), bound);
                    read(Rc::clone(&delivery), batch);
                }
            }
        });
        listen(document.as_ref(), "paste", {
            let delivery = Rc::clone(&delivery);
            move |event: ClipboardEvent| {
                if let Some(transfer) = event.clipboard_data().filter(|transfer| takes(Gesture::Paste, transfer))
                    && let Some(files) = transfer.files().filter(|files| files.length() != 0)
                {
                    event.prevent_default();
                    let batch = snapshot(Source::Gesture(Gesture::Paste), Some(&files), bound);
                    read(Rc::clone(&delivery), batch);
                }
            }
        });
        Self { delivery, picker, input }
    }

    /// In the turn of a person's act; one report through the inbox, at once when refused.
    pub fn pick(&self, token: u32, bound: Bound) {
        let active = web_sys::window().is_some_and(|window| {
            let activation = window.navigator().user_activation();
            !activation.is_undefined() && !activation.is_null() && activation.is_active()
        });
        match self.picker.request(token, bound, active) {
            Ok(()) => {
                self.input.set_multiple(bound.files > 1);
                self.input.click();
            }
            Err(report) => self.delivery.raise(report),
        }
    }
}

impl<R> Delivery<R> {
    fn raise(&self, report: Report) {
        self.inbox.raise((self.wrap)(report));
    }
}

fn listen<E>(target: &EventTarget, kind: &str, listener: impl FnMut(E) + 'static)
where
    E: wasm_bindgen::convert::FromWasmAbi + 'static,
{
    let listener = Closure::<dyn FnMut(E)>::new(listener);
    target
        .add_event_listener_with_callback_and_bool(kind, listener.as_ref().unchecked_ref(), true)
        .expect("files listener");
    // The target holds the listener for the page's life.
    let _listener = listener.into_js_value();
}

fn takes(gesture: Gesture, transfer: &DataTransfer) -> bool {
    gesture.takes(transfer.types().iter().filter_map(|kind| kind.as_string()))
}

fn snapshot(source: Source, list: Option<&FileList>, bound: Bound) -> Batch<web_sys::File> {
    let count = list.map_or(0, FileList::length);
    Batch::new(source, count, bound, |index| {
        let handle = list.and_then(|list| list.get(index)).expect("file at index in the event's list");
        let file = File {
            name: handle.name().into_bytes().into_boxed_slice(),
            kind: handle.type_().into_bytes().into_boxed_slice(),
            size: size(&handle),
            read: Read::Unread,
        };
        (file, handle)
    })
}

#[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "Blob.size is an unsigned Web IDL integer")]
fn size(file: &web_sys::File) -> u64 {
    file.size() as u64
}

fn read<R: 'static>(delivery: Rc<Delivery<R>>, mut batch: Batch<web_sys::File>) {
    let Some((index, file)) = batch.next() else {
        delivery.raise(batch.report());
        return;
    };
    // A rejection becomes undefined; it leaves the file unread and does not stop the batch.
    let reject = Closure::<dyn FnMut(JsValue)>::new(|_| {});
    let settled = file.array_buffer().catch(&reject);
    let mut pending = Some((delivery, batch));
    let resolve = Closure::<dyn FnMut(JsValue)>::new(move |value: JsValue| {
        let (delivery, mut batch) = pending.take().expect("one settlement per file");
        if let Ok(buffer) = value.dyn_into::<js_sys::ArrayBuffer>() {
            batch.whole(index, u64::from(buffer.byte_length()), || {
                js_sys::Uint8Array::new(buffer.as_ref()).to_vec().into_boxed_slice()
            });
        }
        read(delivery, batch);
    });
    let _next = settled.then(&resolve);
    let _reject = reject.into_js_value();
    let _resolve = resolve.into_js_value();
}
