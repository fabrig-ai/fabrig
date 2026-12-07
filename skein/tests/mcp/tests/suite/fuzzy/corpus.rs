//! Routing and refusal rows (skein/docs/design/net/mcp.md, 4 and 8), plus wire examples.

use super::peer::LINE_BYTES;

pub(super) const VERSION: &str = "io.modelcontextprotocol/protocolVersion";
pub(super) const CAPABILITIES: &str = "io.modelcontextprotocol/clientCapabilities";
pub(super) const WEATHER: &str = "get_weather";

// The plan's published MCP examples, compacted to one line per message.
// https://modelcontextprotocol.io/specification/2026-07-28/server/discover
const DISCOVER: &[u8] = br#"{"jsonrpc":"2.0","id":"discover-1","method":"server/discover","params":{"_meta":{"io.modelcontextprotocol/protocolVersion":"2026-07-28","io.modelcontextprotocol/clientInfo":{"name":"ExampleClient","version":"1.0.0"},"io.modelcontextprotocol/clientCapabilities":{}}}}"#;
// https://modelcontextprotocol.io/specification/2026-07-28/basic
const TRACE_CALL: &[u8] = br#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"get_weather","arguments":{"location":"New York"},"_meta":{"io.modelcontextprotocol/protocolVersion":"2026-07-28","io.modelcontextprotocol/clientInfo":{"name":"ExampleClient","version":"1.0.0"},"io.modelcontextprotocol/clientCapabilities":{},"traceparent":"00-0af7651916cd43dd8448eb211c80319c-00f067aa0ba902b7-01"}}}"#;
// https://modelcontextprotocol.io/specification/2026-07-28/server/tools
const LIST_CURSOR: &[u8] =
    br#"{"jsonrpc":"2.0","id":1,"method":"tools/list","params":{"cursor":"optional-cursor-value"}}"#;
const CALL: &[u8] = br#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"get_weather","arguments":{"location":"New York"}}}"#;
// https://modelcontextprotocol.io/specification/2026-07-28/basic/patterns/cancellation
const CANCEL: &[u8] = br#"{"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":"123","reason":"User requested cancellation"}}"#;
// https://modelcontextprotocol.io/specification/2025-03-26/basic/lifecycle
const INITIALIZE: &[u8] = br#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26","capabilities":{"roots":{"listChanged":true},"sampling":{}},"clientInfo":{"name":"ExampleClient","version":"1.0.0"}}}"#;
const INITIALIZED: &[u8] = br#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#;
// https://modelcontextprotocol.io/specification/2025-03-26/basic/utilities/ping
pub(super) const PING: &[u8] = br#"{"jsonrpc":"2.0","id":"123","method":"ping"}"#;
const BATCH: &[u8] = br#"[{"jsonrpc":"2.0","id":10,"method":"tools/list"},{"jsonrpc":"2.0","method":"notifications/initialized"},{"jsonrpc":"2.0","id":"call-1","method":"tools/call","params":{"name":"get_weather","arguments":{"location":"New York"}}},{"foo":"boo"},{"jsonrpc":"2.0","id":11,"method":"ping"},{"jsonrpc":"2.0","id":12,"method":"other"}]"#;
const UNKNOWN_VERSION: &[u8] = br#"{"jsonrpc":"2.0","id":"discover-1","method":"server/discover","params":{"_meta":{"io.modelcontextprotocol/protocolVersion":"1900-01-01","io.modelcontextprotocol/clientInfo":{"name":"ExampleClient","version":"1.0.0"},"io.modelcontextprotocol/clientCapabilities":{}}}}"#;

// The in-flight-id refusal needs a live call; calls.rs sends that row.
// These inputs are also read unedited, so even mutations that break JSON do
// not take the routing and bound cases out of the sweep.
pub(super) const ROWS: &[&[u8]] = &[
    DISCOVER,
    TRACE_CALL,
    LIST_CURSOR,
    CALL,
    CANCEL,
    INITIALIZE,
    INITIALIZED,
    PING,
    BATCH,
    UNKNOWN_VERSION,
    // Legacy routing (including a _meta that does not mark a modern request).
    br#"{"jsonrpc":"2.0","id":-0,"method":"tools/list","params":{"_meta":false}}"#,
    r#"{"jsonrpc":"2.0","id":"é\n\u0000","method":"ping"}"#.as_bytes(),
    br#"{"jsonrpc":"2.0","method":false}"#,
    br#"{"jsonrpc":"2.0","method":"other"}"#,
    b" \t\r",
    // Line, grammar, depth, batch count, object and id admission.
    &[b' '; LINE_BYTES as usize + 1],
    br#"{"jsonrpc":"2.0","id":1,"method":"ping"#,
    br#"{"jsonrpc":"2.0","id":9,"method":"ping","extra":[[[[[[[[0]]]]]]]]}"#,
    b"[]",
    b"[0,1,2,3,4,5,6]",
    b"[[],true,{\"id\":null}]",
    b"true",
    br#"{"jsonrpc":"2.0","id":null,"method":"ping"}"#,
    br#"{"jsonrpc":"2.0","id":1.0,"method":"ping"}"#,
    br#"{"jsonrpc":"2.0","id":"0123456789abcdef","method":"ping"}"#,
    br#"{"jsonrpc":"2.0","id":1,"\u0069d":2,"method":"ping"}"#,
    // Readable ids survive envelope and method-specific refusals.
    br#"{"id":1,"method":"ping"}"#,
    br#"{"jsonrpc":"2.0","id":1,"method":false}"#,
    br#"{"jsonrpc":"2.0","id":1,"method":"ping","method":"tools/list"}"#,
    br#"{"jsonrpc":"2.0","id":1,"method":"ping","params":null}"#,
    br#"{"jsonrpc":"2.0","id":1,"method":"tools/list","params":{"_meta":{"io.modelcontextprotocol/protocolVersion":false}}}"#,
    br#"{"jsonrpc":"2.0","id":1,"method":"tools/list","params":{"_meta":{"io.modelcontextprotocol/protocolVersion":"2026-07-28"}}}"#,
    br#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#,
    br#"{"jsonrpc":"2.0","id":1,"method":"other"}"#,
    br#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"invalid_tool_name"}}"#,
    br#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"get_weather","arguments":[]}}"#,
    br#"{"jsonrpc":"2.0","id":1,"method":"tools/list","params":{"cursor":null,"_meta":{"io.modelcontextprotocol/protocolVersion":"2026-07-28","io.modelcontextprotocol/clientCapabilities":{}}}}"#,
    // One possible answer: the batch writes it when answered, or nothing when cancelled.
    br#"[{"jsonrpc":"2.0","method":"notifications/initialized"},{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"get_weather"}}]"#,
];
