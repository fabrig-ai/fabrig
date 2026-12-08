//! The browser's vocabulary above and below its step machine.

use alloc::boxed::Box;

use skein_lib::stream;
use skein_lib::{Duration, List, Token};

/// A backend node id from Chromium's accessibility tree.
pub type Node = u64;

/// An event from one of the child's pipes.
#[derive(PartialEq, Eq, Debug)]
pub enum Below {
    Commands(stream::Up),
    Replies(stream::Up),
    Errors(stream::Up),
}

/// A request to one of the child's pipes.
#[derive(PartialEq, Eq, Debug)]
pub enum Down {
    Commands(stream::Down),
    Replies(stream::Down),
    Errors(stream::Down),
}

/// What the test asks a browser to do. `Address` reads the page's address, its history's current
/// entry; its terminal is `Event::Address` or `Refused`.
#[derive(PartialEq, Eq, Debug)]
pub enum Request {
    Person {
        person: Token,
        /// An absolute directory for downloads; none denies them.
        downloads: Option<Box<[u8]>>,
    },
    Page {
        person: Token,
        page: Token,
        url: Box<[u8]>,
        requests: bool,
        /// Continue only requests to `file://`.
        files: bool,
    },
    /// Attach to one already-open, unmanaged page at this exact URL in `from`'s context.
    /// Terminal `Opened` or `Closed` for `page`, just as for `Page`.
    AdoptTab {
        from: Token,
        page: Token,
        url: Box<[u8]>,
    },
    Go {
        page: Token,
        op: Token,
        to: Go,
    },
    Find {
        page: Token,
        op: Token,
        query: Query,
    },
    Await {
        page: Token,
        op: Token,
        query: Query,
        expect: Expect,
        within: Duration,
    },
    Press {
        page: Token,
        op: Token,
        node: Node,
        at: Option<Point>,
    },
    Type {
        page: Token,
        op: Token,
        node: Node,
        text: Box<[u8]>,
    },
    Compose {
        page: Token,
        op: Token,
        node: Node,
        text: Box<[u8]>,
    },
    Keys {
        page: Token,
        op: Token,
        node: Node,
        text: Box<[u8]>,
    },
    Key {
        page: Token,
        op: Token,
        key: Key,
        shift: bool,
    },
    /// Arm the page's next file chooser. An empty list cancels it.
    Choose {
        page: Token,
        op: Token,
        files: List<Upload>,
    },
    /// Drop files at the centre of a node's box.
    Drop {
        page: Token,
        op: Token,
        node: Node,
        files: List<Upload>,
    },
    /// Focus the node and paste files into it.
    Paste {
        page: Token,
        op: Token,
        node: Node,
        files: List<Upload>,
    },
    /// Set the viewport in CSS pixels; terminal `Done` or `Refused`.
    Viewport {
        page: Token,
        op: Token,
        width: u32,
        height: u32,
    },
    Address {
        page: Token,
        op: Token,
    },
    Tabs {
        page: Token,
        op: Token,
    },
    Attribute {
        page: Token,
        op: Token,
        selector: Box<[u8]>,
        name: Box<[u8]>,
    },
    Snapshot {
        page: Token,
        op: Token,
    },
    Screenshot {
        page: Token,
        op: Token,
    },
    Elements {
        page: Token,
        op: Token,
        selector: Option<Box<[u8]>>,
    },
    Style {
        page: Token,
        op: Token,
        node: Node,
    },
    Rect {
        page: Token,
        op: Token,
        node: Node,
    },
    Close {
        entity: Token,
    },
}

/// What the browser reports to the test.
#[derive(Debug)]
pub enum Event {
    Ready {
        version: Box<[u8]>,
    },
    Opened {
        page: Token,
    },
    Found {
        op: Token,
        seen: List<Seen>,
        more: u32,
    },
    Met {
        op: Token,
        seen: List<Seen>,
    },
    Missed {
        op: Token,
        seen: List<Seen>,
        more: u32,
    },
    Done {
        op: Token,
    },
    /// The go accepted its page's closing warning; it remains in flight.
    Warned {
        op: Token,
    },
    Refused {
        op: Token,
        why: Refusal,
        detail: Box<[u8]>,
    },
    /// The URL an `Address` request read, whole, at most `Limits::text` bytes; terminal.
    Address {
        op: Token,
        url: Box<[u8]>,
    },
    Tabs {
        op: Token,
        tabs: List<Tab>,
        more: u32,
    },
    Attribute {
        op: Token,
        read: Read,
    },
    Snapshot {
        op: Token,
        text: Box<[u8]>,
    },
    Screenshot {
        op: Token,
        png: Box<[u8]>,
    },
    Elements {
        op: Token,
        elements: List<Element>,
        more: u32,
    },
    Style {
        op: Token,
        style: List<Property>,
    },
    Rect {
        op: Token,
        rect: Option<Rect>,
    },
    /// A completed file, named by its person and the page's suggested name.
    Downloaded {
        person: Token,
        name: Box<[u8]>,
        path: Box<[u8]>,
    },
    Trouble {
        page: Token,
        trouble: Trouble,
        text: Box<[u8]>,
        url: Box<[u8]>,
    },
    /// A main-frame request, reported only where the page asks (testing/browser-vocabulary.md, 1).
    Sent {
        page: Token,
        id: Box<[u8]>,
        load: Box<[u8]>,
        document: bool,
        method: Box<[u8]>,
        url: Box<[u8]>,
    },
    Answered {
        page: Token,
        id: Box<[u8]>,
    },
    /// The browser ended on its own, once, before its `Closed`.
    Ended {
        why: Ending,
        detail: Box<[u8]>,
    },
    Closed {
        owner: Token,
    },
}

/// Why the browser ended (skein/docs/design/testing/browser.md, 3).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ending {
    Pipe,
    Message,
    Unsent,
    Neither,
    Refused,
    Unanswered,
}

/// A file given to a page from memory (skein/docs/design/testing/browser-vocabulary.md, 1).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Upload {
    pub name: Box<[u8]>,
    pub kind: Box<[u8]>,
    pub bytes: Box<[u8]>,
}

/// A person's other tab, as the browser lists it (skein/docs/design/testing/browser-operations.md, 1).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Tab {
    pub url: Box<[u8]>,
    pub title: Box<[u8]>,
    pub opener: bool,
}

/// An element in document order. Its depth counts from the root element.
#[derive(PartialEq, Eq, Debug)]
pub struct Element {
    pub node: Node,
    pub depth: u32,
    pub name: Box<[u8]>,
}

/// A computed CSS property, as Chromium writes it.
#[derive(PartialEq, Eq, Debug)]
pub struct Property {
    pub name: Box<[u8]>,
    pub value: Box<[u8]>,
}

/// A selected element's whole markup attribute, including an empty value.
#[derive(PartialEq, Eq, Debug)]
pub enum Read {
    NoElement,
    NoAttribute,
    Value(Box<[u8]>),
}

/// Where to navigate.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Go {
    Address(Box<[u8]>),
    Reload,
    Back,
    Forward,
}

/// A key action, independent of a keyboard layout.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Key {
    Enter,
    Escape,
    Tab,
    PageUp,
    PageDown,
    End,
    Backspace,
    ArrowUp,
    ArrowDown,
    ArrowLeft,
    ArrowRight,
    /// Select the focused field's whole value with Control+A; `shift` is ignored.
    SelectAll,
    /// A keyboard letter a to z; Alt makes no text (testing/browser-vocabulary.md, section 1).
    Letter {
        letter: u8,
        alt: bool,
    },
}

/// An accessible role and name, optionally scoped beneath a node.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Query {
    pub role: Box<[u8]>,
    pub name: Box<[u8]>,
    pub matching: Match,
    pub within: Option<Node>,
    pub boxes: bool,
}

/// How a node matches the query.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Match {
    Exact,
    Words,
    /// A paragraph's rendered text from its accessibility subtree, not the paragraph's name.
    ParagraphText,
}

/// Whole CSS pixels from the node's box's top left.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Point {
    pub x: u32,
    pub y: u32,
}

/// What an expectation asks of the query's result.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Expect {
    Present,
    Count(u32),
    Absent,
}

/// An accessible node that matched a query.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Seen {
    pub node: Node,
    pub role: Box<[u8]>,
    pub name: Box<[u8]>,
    pub value: Box<[u8]>,
    pub states: States,
    pub rect: Option<Rect>,
}

/// The states exposed in an accessibility node.
#[expect(clippy::struct_excessive_bools, reason = "each state is an independent accessibility property")]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct States {
    pub focused: bool,
    pub disabled: bool,
    pub checked: bool,
    pub expanded: bool,
    pub selected: bool,
    /// A toggle's `pressed` reads `true` (skein/docs/design/testing/browser-vocabulary.md, 1).
    pub pressed: bool,
}

/// A box in whole CSS pixels.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Rect {
    pub x: i64,
    pub y: i64,
    pub width: u64,
    pub height: u64,
}

/// Why an action could not be performed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Refusal {
    Gone,
    Hidden,
    Covered,
    Disabled,
    Crashed,
    Limit,
    Timeout,
    Protocol,
}

/// An error observed in the page.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Trouble {
    Exception,
    Console,
    Log,
    Crash,
    Dialog,
    FileChooser,
    Download,
    Request,
}
