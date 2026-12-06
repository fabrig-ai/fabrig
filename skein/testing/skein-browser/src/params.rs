//! The CDP parameters the browser sends. One description is written twice:
//! measuring before allocation, then writing exactly the measured length.

use alloc::boxed::Box;

use skein_json::writer::{Encoder, Limits as JsonLimits};

use crate::upload::{Action, Files};

#[derive(Debug)]
pub(crate) enum Params<'a> {
    Empty,
    Network,
    InterceptChooser,
    GiveFiles {
        object: &'a [u8],
        action: Action,
        files: &'a Files,
    },
    FetchEnable,
    FetchAnswer {
        id: &'a [u8],
        allow: bool,
    },
    Dialog {
        accept: bool,
    },
    Document,
    Root,
    Tree,
    PushBackend(u64),
    Selector {
        node: u64,
        selector: &'a [u8],
    },
    Node(u64),
    Object(&'a [u8]),
    Context(&'a [u8]),
    Downloads {
        context: &'a [u8],
        directory: Option<&'a [u8]>,
    },
    CancelDownload {
        context: &'a [u8],
        guid: &'a [u8],
    },
    Target {
        url: &'a [u8],
        context: &'a [u8],
    },
    TargetId(&'a [u8]),
    AttachTarget(&'a [u8]),
    Url(&'a [u8]),
    Backend(u64),
    Query {
        object: &'a [u8],
        role: Option<&'a [u8]>,
        name: Option<&'a [u8]>,
    },
    Quads(u64),
    Point {
        x: i64,
        y: i64,
    },
    Mouse {
        kind: &'static [u8],
        x: i64,
        y: i64,
        pressed: bool,
    },
    Text(&'a [u8]),
    Composition(&'a [u8]),
    Key {
        kind: &'static [u8],
        key: &'a [u8],
        code: &'a [u8],
        windows: u64,
        text: &'a [u8],
        modifiers: u64,
        /// The editing command the key's press runs: Chromium on macOS runs none
        /// for a synthesized shortcut (its key bindings are the system's), so a
        /// select-all names `selectAll`, on every system.
        command: Option<&'static [u8]>,
    },
    Viewport {
        width: u64,
        height: u64,
        mobile: bool,
    },
    HistoryEntry(u64),
    Describe {
        backend: u64,
        depth: i64,
    },
}

impl Params<'_> {
    fn limits(&self, length: u32) -> JsonLimits {
        let depth = if let Params::GiveFiles { .. } = self { 5 } else { 4 };
        JsonLimits { depth, length }
    }

    pub(crate) fn measured(&self, limit: u32) -> Option<u32> {
        let mut measure = Encoder::measure(&self.limits(limit));
        self.write(&mut measure);
        measure.measured().ok()
    }

    pub(crate) fn encode(&self, limit: u32) -> Option<Box<[u8]>> {
        let len = self.measured(limit)?;
        let mut writer = Encoder::write(len, &self.limits(limit));
        self.write(&mut writer);
        Some(writer.finish())
    }

    #[expect(clippy::too_many_lines, reason = "one match gives each CDP parameter shape its measured and written form")]
    fn write(&self, json: &mut Encoder) {
        json.object_start();
        match self {
            Params::Empty => {}
            Params::Network => {
                json.key(b"maxTotalBufferSize");
                json.unsigned(0);
                json.key(b"maxResourceBufferSize");
                json.unsigned(0);
                json.key(b"maxPostDataSize");
                json.unsigned(0);
            }
            Params::InterceptChooser => {
                json.key(b"enabled");
                json.boolean(true);
            }
            Params::GiveFiles { object, action, files } => {
                json.key(b"objectId");
                json.string(object);
                files.arguments(*action, json);
            }
            Params::FetchEnable => {
                json.key(b"patterns");
                json.array_start();
                json.object_start();
                json.key(b"urlPattern");
                json.string(b"*");
                json.key(b"requestStage");
                json.string(b"Request");
                json.object_end();
                json.array_end();
            }
            Params::FetchAnswer { id, allow } => {
                json.key(b"requestId");
                json.string(id);
                if !*allow {
                    json.key(b"errorReason");
                    json.string(b"BlockedByClient");
                }
            }
            Params::Dialog { accept } => {
                json.key(b"accept");
                json.boolean(*accept);
            }
            Params::Root | Params::Tree => {
                json.key(b"depth");
                json.signed(if let Params::Root = self { 0 } else { -1 });
                json.key(b"pierce");
                json.boolean(false);
            }
            Params::Selector { node, selector } => {
                json.key(b"nodeId");
                json.unsigned(*node);
                json.key(b"selector");
                json.string(selector);
            }
            Params::PushBackend(node) => {
                json.key(b"backendNodeIds");
                json.array_start();
                json.unsigned(*node);
                json.array_end();
            }
            Params::Node(node) => {
                json.key(b"nodeId");
                json.unsigned(*node);
            }
            Params::Document => {
                json.key(b"expression");
                json.string(b"document");
            }
            Params::Object(object) => {
                json.key(b"objectId");
                json.string(object);
            }
            Params::Context(context) => {
                json.key(b"browserContextId");
                json.string(context);
            }
            Params::Downloads { context, directory } => {
                json.key(b"browserContextId");
                json.string(context);
                json.key(b"behavior");
                json.string(if directory.is_some() { b"allowAndName" } else { b"deny" });
                json.key(b"eventsEnabled");
                json.boolean(true);
                if let Some(directory) = directory {
                    json.key(b"downloadPath");
                    json.string(directory);
                }
            }
            Params::CancelDownload { context, guid } => {
                json.key(b"browserContextId");
                json.string(context);
                json.key(b"guid");
                json.string(guid);
            }
            Params::Target { url, context } => {
                json.key(b"url");
                json.string(url);
                json.key(b"browserContextId");
                json.string(context);
            }
            Params::TargetId(target) => {
                json.key(b"targetId");
                json.string(target);
            }
            Params::AttachTarget(target) => {
                json.key(b"targetId");
                json.string(target);
                json.key(b"flatten");
                json.boolean(true);
            }
            Params::Url(url) => {
                json.key(b"url");
                json.string(url);
            }
            Params::Backend(backend) | Params::Quads(backend) => {
                json.key(b"backendNodeId");
                json.unsigned(*backend);
            }
            Params::Query { object, role, name } => {
                json.key(b"objectId");
                json.string(object);
                if let Some(role) = role {
                    json.key(b"role");
                    json.string(role);
                }
                if let Some(name) = name {
                    json.key(b"accessibleName");
                    json.string(name);
                }
            }
            Params::Point { x, y } => {
                json.key(b"x");
                json.signed(*x);
                json.key(b"y");
                json.signed(*y);
                json.key(b"includeUserAgentShadowDOM");
                json.boolean(true);
            }
            Params::Mouse { kind, x, y, pressed } => {
                json.key(b"type");
                json.string(kind);
                json.key(b"x");
                json.signed(*x);
                json.key(b"y");
                json.signed(*y);
                if *pressed {
                    json.key(b"button");
                    json.string(b"left");
                    json.key(b"buttons");
                    json.unsigned(1);
                    json.key(b"clickCount");
                    json.unsigned(1);
                } else {
                    json.key(b"button");
                    json.string(b"left");
                    json.key(b"buttons");
                    json.unsigned(0);
                    json.key(b"clickCount");
                    json.unsigned(1);
                }
            }
            Params::Text(text) => {
                json.key(b"text");
                json.string(text);
            }
            Params::Composition(text) => {
                json.key(b"text");
                json.string(text);
                json.key(b"selectionStart");
                json.unsigned(skein_lib::len_u64(text.len()));
                json.key(b"selectionEnd");
                json.unsigned(skein_lib::len_u64(text.len()));
            }
            Params::Key { kind, key, code, windows, text, modifiers, command } => {
                json.key(b"type");
                json.string(kind);
                json.key(b"key");
                json.string(key);
                json.key(b"code");
                json.string(code);
                json.key(b"windowsVirtualKeyCode");
                json.unsigned(*windows);
                json.key(b"text");
                json.string(text);
                if *modifiers != 0 {
                    json.key(b"modifiers");
                    json.unsigned(*modifiers);
                }
                if let Some(command) = command {
                    json.key(b"commands");
                    json.array_start();
                    json.string(command);
                    json.array_end();
                }
            }
            Params::Viewport { width, height, mobile } => {
                json.key(b"width");
                json.unsigned(*width);
                json.key(b"height");
                json.unsigned(*height);
                json.key(b"deviceScaleFactor");
                json.unsigned(1);
                json.key(b"mobile");
                json.boolean(*mobile);
            }
            Params::HistoryEntry(entry) => {
                json.key(b"entryId");
                json.unsigned(*entry);
            }
            Params::Describe { backend, depth } => {
                json.key(b"backendNodeId");
                json.unsigned(*backend);
                json.key(b"depth");
                json.signed(*depth);
                json.key(b"pierce");
                json.boolean(true);
            }
        }
        json.object_end();
    }
}
