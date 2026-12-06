//! File arguments for CDP, never paths (skein/docs/design/testing/browser-operations.md, 1).

use alloc::boxed::Box;
use skein_json::writer::Encoder;
use skein_lib::{
    List, Writer,
    base64::{self, Alphabet},
};

use crate::boundary::{Refusal, Upload};

#[derive(Clone, Copy, Debug)]
pub(crate) enum Action {
    Choose,
    Drop { x: i64, y: i64 },
    Paste,
}

/// The files' metadata and base64 bytes. This is measured again with the enclosing CDP command.
#[derive(Debug)]
pub(crate) struct Files(Box<[Upload]>);

impl Files {
    #[expect(clippy::disallowed_methods, reason = "file metadata crosses CDP as UTF-8 JSON strings")]
    pub(crate) fn prepare(mut files: List<Upload>, limit: u32) -> Result<Self, Refusal> {
        // Each file takes at least one byte besides its three fields.
        let mut room =
            skein_lib::usize_of(limit).checked_sub(skein_lib::usize_of(files.len())).ok_or(Refusal::Limit)?;
        for file in &files {
            let bytes = u32::try_from(file.bytes.len()).or(Err(Refusal::Limit))?;
            let bytes = skein_lib::usize_of(encoded_len(bytes).ok_or(Refusal::Limit)?);
            for size in [file.name.len(), file.kind.len(), bytes] {
                room = room.checked_sub(size).ok_or(Refusal::Limit)?;
            }
            if core::str::from_utf8(&file.name).is_err() || core::str::from_utf8(&file.kind).is_err() {
                return Err(Refusal::Protocol);
            }
        }
        for file in files.iter_mut() {
            let bytes = u32::try_from(file.bytes.len()).expect("measured file");
            let mut out = Writer::new(skein_lib::usize_of(encoded_len(bytes).expect("measured encoding")));
            base64::encode(Alphabet::Standard, &file.bytes, &mut out).expect("measured room");
            file.bytes = out.finish();
        }
        Ok(Self(files.into_boxed()))
    }

    pub(crate) fn arguments(&self, action: Action, json: &mut Encoder) {
        json.key(b"functionDeclaration");
        json.string_parts(&[b"function(files, x, y) {", MAKE_FILES, action.body(), b"}"]);
        json.key(b"returnByValue");
        json.boolean(true);
        json.key(b"arguments");
        json.array_start();
        json.object_start();
        json.key(b"value");
        json.array_start();
        for file in &self.0 {
            json.object_start();
            json.key(b"name");
            json.string(&file.name);
            json.key(b"kind");
            json.string(&file.kind);
            json.key(b"bytes");
            json.string(&file.bytes);
            json.object_end();
        }
        json.array_end();
        json.object_end();
        if let Action::Drop { x, y } = action {
            for coordinate in [x, y] {
                json.object_start();
                json.key(b"value");
                json.signed(coordinate);
                json.object_end();
            }
        }
        json.array_end();
    }
}

fn encoded_len(bytes: u32) -> Option<u32> {
    base64::encoded_len(Alphabet::Standard, bytes)
}

// Only the kit's fixed functions are source code; file metadata and contents are arguments.
const MAKE_FILES: &[u8] = br"
    const transfer = new DataTransfer();
    for (const {name, kind, bytes} of files) {
        const data = Uint8Array.from(atob(bytes), c => c.charCodeAt(0));
        transfer.items.add(new File([data], name, {type: kind, lastModified: 0}));
    }
";

impl Action {
    fn body(self) -> &'static [u8] {
        match self {
            Self::Choose => {
                br"
                if (!(this instanceof HTMLInputElement) || this.type !== 'file') {
                    throw new Error('file chooser did not name a file input');
                }
                if (files.length === 0) {
                    this.dispatchEvent(new Event('cancel', {bubbles: true}));
                    return;
                }
                this.files = transfer.files;
                this.dispatchEvent(new Event('input', {bubbles: true, composed: true}));
                this.dispatchEvent(new Event('change', {bubbles: true}));
            "
            }
            Self::Drop { .. } => {
                br"
                for (const type of ['dragenter', 'dragover', 'drop']) {
                    this.dispatchEvent(new DragEvent(type, {
                        bubbles: true, cancelable: true, composed: true,
                        clientX: x, clientY: y, dataTransfer: transfer
                    }));
                }
            "
            }
            Self::Paste => {
                br"
                let target = this.getRootNode().activeElement || this.ownerDocument.activeElement;
                while (target?.shadowRoot?.activeElement) target = target.shadowRoot.activeElement;
                if (!target) throw new Error('no focused element for paste');
                target.dispatchEvent(new ClipboardEvent('paste', {
                    bubbles: true, cancelable: true, composed: true, clipboardData: transfer
                }));
            "
            }
        }
    }
}
