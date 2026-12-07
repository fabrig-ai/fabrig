//! MCP examples (skein/docs/design/net/mcp.md, 12).

// https://modelcontextprotocol.io/specification/2026-07-28/server/discover
pub(super) const DISCOVER_REQUEST: &[u8] = br#"{
  "jsonrpc": "2.0",
  "id": "discover-1",
  "method": "server/discover",
  "params": {
    "_meta": {
      "io.modelcontextprotocol/protocolVersion": "2026-07-28",
      "io.modelcontextprotocol/clientInfo": {
        "name": "ExampleClient",
        "version": "1.0.0"
      },
      "io.modelcontextprotocol/clientCapabilities": {}
    }
  }
}"#;

// https://modelcontextprotocol.io/specification/2026-07-28/server/discover
pub(super) const DISCOVER_RESULT: &[u8] = br#"{
  "jsonrpc": "2.0",
  "id": "discover-1",
  "result": {
    "resultType": "complete",
    "supportedVersions": ["2026-07-28"],
    "capabilities": {
      "tools": {},
      "resources": {}
    },
    "_meta": {
      "io.modelcontextprotocol/serverInfo": {
        "name": "ExampleServer",
        "version": "1.0.0"
      }
    },
    "instructions": "This server provides weather and resource utilities.",
    "ttlMs": 3600000,
    "cacheScope": "public"
  }
}"#;

// https://modelcontextprotocol.io/specification/2026-07-28/basic/versioning
pub(super) const VERSION_ERROR: &[u8] = br#"{
  "jsonrpc": "2.0",
  "id": 1,
  "error": {
    "code": -32022,
    "message": "Unsupported protocol version",
    "data": {
      "supported": ["2026-07-28", "2025-11-25"],
      "requested": "1900-01-01"
    }
  }
}"#;

// https://modelcontextprotocol.io/specification/2026-07-28/basic
pub(super) const TRACE_CALL: &[u8] = br#"{
  "jsonrpc": "2.0",
  "id": 2,
  "method": "tools/call",
  "params": {
    "name": "get_weather",
    "arguments": {
      "location": "New York"
    },
    "_meta": {
      "io.modelcontextprotocol/protocolVersion": "2026-07-28",
      "io.modelcontextprotocol/clientInfo": {
        "name": "ExampleClient",
        "version": "1.0.0"
      },
      "io.modelcontextprotocol/clientCapabilities": {},
      "traceparent": "00-0af7651916cd43dd8448eb211c80319c-00f067aa0ba902b7-01"
    }
  }
}"#;

// https://modelcontextprotocol.io/specification/2026-07-28/server/tools
pub(super) const LIST_REQUEST: &[u8] = br#"{
  "jsonrpc": "2.0",
  "id": 1,
  "method": "tools/list",
  "params": {
    "cursor": "optional-cursor-value"
  }
}"#;

// https://modelcontextprotocol.io/specification/2026-07-28/server/tools
pub(super) const LIST_RESULT: &[u8] = br#"{
  "jsonrpc": "2.0",
  "id": 1,
  "result": {
    "resultType": "complete",
    "tools": [
      {
        "name": "get_weather",
        "title": "Weather Information Provider",
        "description": "Get current weather information for a location",
        "inputSchema": {
          "type": "object",
          "properties": {
            "location": {
              "type": "string",
              "description": "City name or zip code"
            }
          },
          "required": ["location"]
        },
        "icons": [
          {
            "src": "https://example.com/weather-icon.png",
            "mimeType": "image/png",
            "sizes": ["48x48"]
          }
        ]
      }
    ],
    "nextCursor": "next-page-cursor",
    "ttlMs": 300000,
    "cacheScope": "public"
  }
}"#;

// https://modelcontextprotocol.io/specification/2026-07-28/server/tools
pub(super) const CALL_REQUEST: &[u8] = br#"{
  "jsonrpc": "2.0",
  "id": 2,
  "method": "tools/call",
  "params": {
    "name": "get_weather",
    "arguments": {
      "location": "New York"
    }
  }
}"#;

// https://modelcontextprotocol.io/specification/2026-07-28/server/tools
pub(super) const CALL_RESULT: &[u8] = r#"{
  "jsonrpc": "2.0",
  "id": 2,
  "result": {
    "resultType": "complete",
    "content": [
      {
        "type": "text",
        "text": "Current weather in New York:\nTemperature: 72°F\nConditions: Partly cloudy"
      }
    ],
    "isError": false
  }
}"#
.as_bytes();

// https://modelcontextprotocol.io/specification/2026-07-28/server/tools
pub(super) const TOOL_ERROR: &[u8] = br#"{
  "jsonrpc": "2.0",
  "id": 3,
  "error": {
    "code": -32602,
    "message": "Unknown tool: invalid_tool_name"
  }
}"#;

// https://modelcontextprotocol.io/specification/2026-07-28/server/tools
pub(super) const CALL_FAILURE: &[u8] = br#"{
  "jsonrpc": "2.0",
  "id": 4,
  "result": {
    "resultType": "complete",
    "content": [
      {
        "type": "text",
        "text": "Invalid departure date: must be in the future. Current date is 08/08/2025."
      }
    ],
    "isError": true
  }
}"#;

// https://modelcontextprotocol.io/specification/2026-07-28/basic/patterns/cancellation
pub(super) const CANCEL: &[u8] = br#"{
  "jsonrpc": "2.0",
  "method": "notifications/cancelled",
  "params": {
    "requestId": "123",
    "reason": "User requested cancellation"
  }
}"#;

// https://modelcontextprotocol.io/specification/2025-03-26/basic/lifecycle
pub(super) const INITIALIZE: &[u8] = br#"{
  "jsonrpc": "2.0",
  "id": 1,
  "method": "initialize",
  "params": {
    "protocolVersion": "2025-03-26",
    "capabilities": {
      "roots": {
        "listChanged": true
      },
      "sampling": {}
    },
    "clientInfo": {
      "name": "ExampleClient",
      "version": "1.0.0"
    }
  }
}"#;

// https://modelcontextprotocol.io/specification/2025-03-26/basic/lifecycle
pub(super) const INITIALIZE_RESULT: &[u8] = br#"{
  "jsonrpc": "2.0",
  "id": 1,
  "result": {
    "protocolVersion": "2025-03-26",
    "capabilities": {
      "logging": {},
      "prompts": {
        "listChanged": true
      },
      "resources": {
        "subscribe": true,
        "listChanged": true
      },
      "tools": {
        "listChanged": true
      }
    },
    "serverInfo": {
      "name": "ExampleServer",
      "version": "1.0.0"
    },
    "instructions": "Optional instructions for the client"
  }
}"#;

// https://modelcontextprotocol.io/specification/2025-03-26/basic/lifecycle
pub(super) const INITIALIZED: &[u8] = br#"{
  "jsonrpc": "2.0",
  "method": "notifications/initialized"
}"#;

// https://modelcontextprotocol.io/specification/2025-03-26/basic/utilities/ping
pub(super) const PING: &[u8] = br#"{
  "jsonrpc": "2.0",
  "id": "123",
  "method": "ping"
}"#;

// https://modelcontextprotocol.io/specification/2025-03-26/basic/utilities/ping
pub(super) const PING_RESULT: &[u8] = br#"{
  "jsonrpc": "2.0",
  "id": "123",
  "result": {}
}"#;
