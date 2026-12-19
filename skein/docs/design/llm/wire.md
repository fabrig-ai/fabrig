Contract: what skein's LLM client sends to and reads from OpenAI's Responses route and Anthropic's Messages route, the limits an owner's declaration derives, a provider's list of models, and the stored form of a replay envelope; the providers' routes read these requests, owners configure by these quantities, and applications keep replay envelopes across versions.

# LLM calls: bounds and wire format

What it is for, and why, is the area's map, [`README.md`](README.md). The derivation is `skein-llm`'s `derive`; the dialects are its `openai`, `anthropic` and `translate`; classification is `wire`'s `failure`; the list is `list`; the envelope is `replay`. Recorded Anthropic exchanges, the response grammar the decoder is held to, are the world's [fixtures](../../../tests/llm/tests/fixtures/anthropic/README.md); the public route's cases are synthetic and say so.

## Bounds

Every limit of the client is derived from declared quantities. `Limits` holds one set per route, OpenAI's public route (`openai`) and Anthropic's (`anthropic`), as their heads, events, replay and output caps differ; a connection takes its endpoint's.

### Declared quantities

```rust
pub struct Declared {
    pub window: u32,              // prompt tokens the largest model accepts
    pub output: u32,              // completion tokens, reasoning included
    pub reasoning_item: u32,      // bytes of one opaque reasoning item as the provider sends it
    pub tool_payload: u32,        // bytes of one tool call's arguments once unescaped
    pub calls_per_response: u32,  // tool calls in one completion
    pub conversations: u32,       // calls outstanding at once, across the owner
    pub tools: u32,               // tools one request offers, at most
    pub history_items: u32,       // messages and blocks one request carries, at most
}
```

- **Per model:** window, output and reasoning item. An endpoint serves the models its owner sends to it, and its declaration takes the largest of each.
- **Per deployment:** tool payload, calls per response and conversations.
- **Counts, from the owner:** the tools one request offers and the history items it carries.
- **Configuration declares quantities, never byte limits.** `Limits` stays a plain value, so a test may build one by hand or lower any limit after deriving it.

### Derived limits

`Limits::derive(&Declared) -> Result<Limits, Violation>` computes every limit, for every route, with checked arithmetic. An overflow, or a relationship below that does not hold, is a `Violation` naming it. Two factors are the derivation's own:

- **`ESCAPE` = 6:** the most bytes JSON escaping makes of one byte (`\u00XX`).
- **`TOKEN_BYTES` = 8:** the bytes of text one token is allowed to stand for.

| Limit | Rule | What it bounds |
|---|---|---|
| request | window × `TOKEN_BYTES` × `ESCAPE` | one encoded request |
| answer | output × `TOKEN_BYTES` | what the model writes in one completion: text, refusals, call IDs, names and arguments |
| input | tool payload × `ESCAPE` | one call's argument text as received; past it, an oversize block |
| reasoning | reasoning item | one reasoning item: Responses' encrypted content, Anthropic's thinking and signature |
| metadata | the dialect's constant | one block's other replay metadata: item IDs, phase |
| output items | 2 × calls per response + 2 | blocks in one completion: each call with a reasoning block before it, a text and a refusal. A reasoning block is a run of consecutive reasoning items, and a part's index within an item is not an item |
| strings | the larger of answer and reasoning | the longest single string the decoder keeps |
| retained tokens | the dialect's fixed fields + reasoning | tokens kept from one event: an opaque value takes at most a token per byte |
| retained text | the largest of answer, input and reasoning, + the dialect's constant for its short kept fields | bytes of text kept from one event, unescaped |
| receiving | answer + output items × reasoning + one event's retained values | what one call holds of its answer at once: its memory reservation, beside its measured request |
| skip | request + `ESCAPE` × receiving | bytes of one event the dialect scans without keeping; the SSE reader's line and event limits |
| tools | the declared `tools` | tools in one request |
| history items | the declared `history_items` | messages and blocks in one request |

- **A request carrying more** than a count allows, within its byte limit, is refused by name, as any count past its bound is.
- **Replay values are charged at their total:** each block's item IDs, phase and opaque values are held at their own length and charged at the total the completion's blocks keep, within the receiving reservation.
- **Sent text has no cap of its own.** A string the caller sends is bounded by the request as a whole.
- **Route constants,** the same on both routes: the response head 16 KiB and 128 fields; the error body 16 KiB; the failure detail 1 KiB; the report's code, request id and field 128 bytes each (`REPORT_BYTES`).
- **The request head's limit** is measured per endpoint, from its headers and the owner's bound on a credential's value.
- **The error body** is evidence for the failure's detail and its finer class. A body past its bound is kept up to the bound and not parsed: the call fails with the class its status and head give, its detail says that the body was cut, and the connection closes rather than drain the rest. `Cap::ErrorBody` names a zero bound refused at admission.
- **The report** holds the provider's error code, else its type; its request id, from the response head; and the field it names (`param`). A value past its bound is left empty, never clipped. A failure before a response head has an empty report; a local failure after one carries the request id alone.

### Relationships checked at startup

Each is checked when the limits are derived or composed, and a violation refuses the configuration and names the relationship:

- **input ≤ answer;**
- **output items ≥ calls per response,** and **strings ≥ input** and **≥ reasoning;**
- **the largest call's reservation ≤ the memory pool,** for each endpoint, where the connection component is made;
- **connections ≥ calls**, the declared conversations, where the connection component is made;
- **demands fit their caps:** the SSE reader's chunk within HTTP's read, the tokenizer's largest demand within the reader's data face, HTTP's largest read and room within the transport's, where the connection component is made;
- **an Anthropic endpoint's declared output is not zero,** as `max_tokens` is a nonzero `u32`; a declaration for one route is never refused for another's.

## Decoding

- **Each event's data streams** from the SSE reader into a JSON tokenizer and the selective collector. The dialect's filter names the paths it reads. Every other value is scanned, checked as JSON, counted against the skip cap, and never stored.
- **Responses keeps** an event's `type`, its indexes, its item ID and delta; of an item, its type, IDs, name, status, phase, content parts' text, arguments (under the input limit) and encrypted reasoning (under the reasoning limit), and an unknown item whole, as opaque replay under the reasoning limit; of `response`, its status, the known usage fields, its `service_tier`, error and incomplete details. It never keeps `response.output`, `instructions`, `tools` or per-item usage attribution. A completed reasoning item's `summary_text` entries can be kept for display, at most 16 KiB of UTF-8 a completion (`REASONING_SUMMARY_BYTES`), in spare room only. Summary delta and summary-only progress events yield no output and consume none of the answer, reasoning, or retained-value allowance.
- **Of an error,** each dialect keeps its type, code, message, the field it names (`param`) and the reset it gives, and of the response head the route's request id and rate-limit fields.
- **Anthropic keeps** each event type's known fields, its usage's `speed` among them; a thinking block whole, its extension fields included, under the reasoning limit, so that its replay is exact; tool input under the input limit; and an unknown native block whole. Its events are told apart by their SSE event name.
- **Items and blocks are tagged:** a Responses output item by its `type`, an Anthropic content block by its `type`. A known type keeps its fields; an unknown one is kept whole under the reasoning cap, whatever the order of its fields.
- **Retained values are bounded** by the retained-token and string limits. A value past its limit is `Limit { which }`, except a tool call's arguments, which become an oversize block, and a Responses reasoning item under the owner's opt-in, which becomes a dropped block.
- **Summary text is scrubbed** of the exact nonempty credential sent on that attempt; a summary whose private text cannot be removed within the call's bounds is omitted. A credential never reaches a report or replay.
- **Arguments stay text.** Responses' arguments are a string holding JSON; the decoder keeps the string's text and never parses it.
- **Bodies** go up in bounded pieces using HTTP's room. A success must be identity-encoded SSE; a non-success response is read as a bounded JSON error. A provider's retry hints are data in the failure, never a retry.

## Encoding

- **The same input encodes to the same bytes.** The same prompt, endpoint, credential, request options and limits give the same request head and body: fixed key order, compact JSON, no clock, no randomness. Per-call headers are a function of the prompt alone.
- **Replay is deterministic.** The dialect writes provider metadata, reasoning and arguments from what it kept, the same way every time; a Responses reasoning item's `summary` is written `[]`.
- **JSON text a request carries,** such as a call's arguments a dialect sends as an object, is written in the compact serializer's spelling: no insignificant whitespace, and escapes as the serializer writes them.
- **Reserved header names.** An endpoint's configured headers may not name, in any case, `host`, `authorization`, `x-api-key`, `chatgpt-account-id`, `session_id`, `session-id`, `thread-id`, `content-type`, `accept`, `accept-encoding`, `content-encoding`, `content-length`, `transfer-encoding` or `connection`.
- **A credential** is sent as its route takes it; a call without one sends no credential field.

## The Anthropic route

`Endpoint::anthropic()` is `api.anthropic.com` and `/v1/messages`. A request sends `stream:true`, native `messages`, tool `input_schema`, and `max_tokens`. Signed and redacted thinking are replayed as native opaque values, tool names and IDs are unchanged, and tool results keep their native `is_error`. The decoder checks message and block order, delta types, cumulative usage patches and completion at `message_stop`.

- **A key.** A key goes in `x-api-key`, with no `Authorization` field, and `anthropic-version` goes with it (`2023-06-01` unless the endpoint's headers set it). A bearer is refused at admission. No beta flag is sent unless the endpoint's headers name one. A call without a credential sends neither field, and still sends `anthropic-version`.
- **`max_tokens`** is the prompt's output cap; a prompt without one sends the endpoint's declared output. A cap above the declared output is refused at admission.
- **Affinity** has no wire effect: a prompt encodes to the same bytes with and without it.
- **Breakpoints.** `system` is a block array, and its last block carries `cache_control: {"type":"ephemeral"}`. A second marker, the tail, goes on the last block of the last message that may carry one: text, tool use or tool result, never thinking or redacted thinking. No `ttl` is written. Empty instructions have no system marker, and a last message without an eligible block has no tail. The system marker stays where it is as a conversation grows; the tail moves to the new end.
- **Tool choice.** `Auto` sends no `tool_choice`; `None` sends `{"type":"none"}`; `Only` renders as `Auto`. Where `calls_per_response` is 1, `Auto` and `Only` send `{"type":"auto","disable_parallel_tool_use":true}` instead.
- **Usage.** `input_tokens` is input, `cache_read_input_tokens` cache read, `cache_creation_input_tokens` cache write and `output_tokens` output. Reasoning is `None`. A cumulative patch replaces a field only when it reports that field.
- **Cut calls.** A `tool_use` whose input is unfinished when the message stops at `max_tokens` arrives as `Block::Cut`, with the partial input text, never parsed.
- **Thinking past the reasoning limit** is always `Limit`.
- **Thinking is adaptive.** A prompt's effort, one of `low`, `medium`, `high`, `xhigh` and `max`, sends `thinking: {"type":"adaptive"}` and `output_config: {"effort": EFFORT}`; a prompt with no effort sends neither. Any other effort, `off` and `none` among them, is refused at admission as `Unsupported`, so no request carries `{"type":"disabled"}`.
- **Speed.** A prompt's speed sends `speed: NAME`; a prompt with none sends nothing. No beta flag goes with it. `usage.speed`, in `message_start`'s usage or a later `message_delta`'s, is the completion's served speed, the last one reported.
- **No sampling settings.** No request carries `temperature`, `top_p` or `top_k`.
- **History only grows.** Each earlier turn's thinking is written as it was given, whole and in order, and markers move without touching a block's content.
- **Failures, by the error's type before the status.** `authentication_error` is `Unauthorized`; `permission_error` is `Refused`; `billing_error` is `Exhausted` with no reset; `rate_limit_error` is `RateLimited`; `overloaded_error` is `Overloaded`; `api_error` is `Unavailable`; an error whose type is `request_too_large` or `context_length_exceeded`, or whose message holds `prompt is too long`, is `ContextTooLong`; any other `invalid_request_error` is `Invalid`. A type it does not name falls to the status, as on the public route. An `error` event in the stream, after a head that said 200, of a type this list does not name is `Unavailable`, its type kept in the report. Anthropic names no field, so its report's field is empty. The request id is the head's `request-id`.

## The public Responses route

OpenAI's public Responses API, `Provider::OpenAi`: `Endpoint::openai()` is `api.openai.com` and `/v1/responses`. An API key and a sign-in's access token both go as `Authorization: Bearer`, and the request is the same for both.

A request carries, in this order, `model`, `instructions`, `stream:true`, `store:false`, `include: ["reasoning.encrypted_content"]`, `tools` (each `{"type":"function", name, description, parameters, "strict":false}`), `tool_choice`, `parallel_tool_calls`, the whole context in `input`, the reasoning options, `prompt_cache_key` and `service_tier` where given, and `"text":{"verbosity":"low"}`. The owned request, `openai::Request`, is written the same way, and its decoder reads back what it wrote. It never carries `previous_response_id`, nor a field a plan's route refuses: `background`, `conversation`, `max_output_tokens`, `max_tool_calls`, `metadata`, `moderation`, `multi_agent`, `prompt`, `prompt_cache_retention`, `safety_identifier`, `temperature`, `top_logprobs`, `top_p`, `truncation` or `user`. So admission refuses an explicit output-token cap as `Unsupported`.

- **Reasoning.** When a request sends `reasoning.effort`, it also sends `reasoning.summary: "auto"` unless the caller suppresses it for this attempt; suppressing it changes nothing else. A request without effort adds no summary option. On input replay, the reasoning item's `summary` is sent as `[]`, for each item of a reasoning run; its ID, encrypted content, other fields and order are kept.
- **A summary refusal.** A decoded HTTP 4xx error envelope whose `error.param` is exactly `reasoning.summary` gives the caller refusal evidence. An SSE error, a message that only mentions the parameter, or an unreadable error envelope does not.
- **Response media type.** A missing `Content-Type` is accepted. An explicit type must be `text/event-stream` (case-insensitive, parameters ignored); duplicate types are refused. A refusal names the media type within 64 bytes, or says missing, duplicate, invalid or too long, and carries neither parameters nor body text.
- **Affinity.** The key renders as 36 bytes, lowercase hexadecimal in the 8-4-4-4-12 form of a UUID, in the body as `prompt_cache_key` and in the call's `session_id` header. The thread is not rendered, and no `thread-id` header is sent. A prompt without affinity sends neither, and a list's request carries no `session_id`.
- **Tool choice.** `Auto` sends `"auto"`, `None` sends `"none"`, and `Only` sends `"auto"`. `parallel_tool_calls` is false where `calls_per_response` is 1, and true above it.
- **Usage.** `input_tokens_details.cached_tokens` is cache read; `input_tokens_details.cache_write_tokens`, when present, is cache write; `input_tokens` less the parts that are reported is input, and `None` when `input_tokens` is below their sum; `output_tokens` is output; `output_tokens_details.reasoning_tokens` is reasoning. A field absent from the wire is `None`.
- **Service tier.** A prompt's speed sends `service_tier: NAME`; a prompt with none sends nothing. The `service_tier` of `response.completed` or `response.incomplete` is the completion's served speed.
- **Cut calls.** A response that ends incomplete for its output limit with a function call unfinished delivers that call as `Block::Cut`.
- **Reasoning past its limit** is a `Limit` failure naming the reasoning limit, unless the owner opted in to dropping it: then `Block::Dropped { bytes }` takes its place, and the dialect sends nothing for it.
- **Success is `response.completed`,** which completes with `Stop::EndTurn`. `response.incomplete` completes with the stop it names, `MaxTokens` or `Refusal`. `response.failed`, or an `error` event, fails as its error's code says, as an HTTP error does; a stream that ends without one of them fails as `Protocol`.
- **A compressed body.** An endpoint may say that it takes a request body in gzip (`Content-Encoding: gzip`). The client then compresses the rendered body whole into one gzip member at the fast level and sends the compressed bytes with their length, but only while the rendered body and the compressed copy's worst case together stay within the request bound; a larger body is sent as rendered. Every bound stays on the body as rendered. `Endpoint::openai()` does not take gzip.
- **The request id** is the head's `x-request-id`.
- **Failures, by code before status.** The error's `code`, else its `type`, decides where the table names it. Otherwise the status does: 401 is `Unauthorized`; 403 `Invalid` where its body decoded as the dialect's error, else `Unavailable`; 404 and 422 `Invalid`; 400 and 413 `ContextTooLong` where the error says so, else `Invalid`; 429 `RateLimited`; 529 `Overloaded`; another 5xx `Overloaded` where its code, else type, is `overloaded_error`, else `Unavailable`; any other status `Unavailable`. In the stream, after a head that said 200, a `response.failed` or `error` event whose code, else type, the table does not name is `Unavailable`, the code kept in the report. A well-formed failure event is the provider's answer, never `Protocol`.

| Code (status) | Failure |
|---|---|
| `subscription_sharing_usage_limit_exceeded` (429, or in `response.failed`) | `Exhausted`, its reset only where the response gives one: the error's `resets_in_seconds`, else its `resets_at` less the wall's seconds, else `retry-after`; a reset of zero is none |
| `insufficient_quota` (429) | `Exhausted`, with no reset |
| `rate_limit_exceeded` (429, or in `response.failed` or `error`) | `RateLimited`, its delay as the map says |
| `overloaded_error` | `Overloaded` |
| `subscription_sharing_user_not_eligible`, `chatpass_v2_scope_not_authorized`, `chatpass_v2_invalid_authorization_context` (403) | `Refused` |
| `subscription_sharing_usage_unavailable`, `subscription_sharing_user_unavailable` (503) | `Unavailable` |
| `subscription_sharing_unsupported_capability` (400) | `Unsupported`, the report's field from `error.param` |
| `subscription_sharing_route_not_supported` (403) | `Invalid` |
| `subscription_sharing_invalid_user`, `invalid_api_key` (401) | `Unauthorized` |
| `context_length_exceeded` (400) | `ContextTooLong` |

## A provider's list

`skein_llm::list` says what a route's list of models looks like; it is pure, and `skein_llm_connection::list::Exchange` makes the request.

- **The request:** `GET /v1/models` on the route, its credential sent as a call's is. Anthropic's is `/v1/models?limit=1000`, and carries its version header as a call does. It is one request: a page past the first isn't read.
- **What it gives:** rows of `Listed`, in the provider's order: a `name`, and, where the provider says them, a `shown` name, a `window`, an `output` and the `efforts`, low to high.

  | Route | The rows | Each row |
  |---|---|---|
  | Responses, a plan's token | `models` | `slug`, `display_name`; a row whose `visibility` isn't `list` is left out |
  | Responses, a key | `data` | `id` |
  | Anthropic | `data` | `id`, `display_name`, `max_input_tokens`, `max_tokens`; an effort, of `low`, `medium`, `high`, `xhigh` and `max` in that order, where `capabilities.effort.<effort>.supported` is true |

  Responses tells the two forms apart by whether the document has `models`; a document without the route's member, or whose member is no array, is unreadable. An unknown member is passed over; a row with no name or one past 128 bytes is left out, and so is a shown name past 64 bytes, with the row kept. A number past `u32`, or of 0, is left out, with the row kept.
- **Its bounds,** `list::Limits`: the body, 1 MiB by default, where a longer one is unreadable; the rows kept, 256 by default, the provider's first.

## The replay envelope

`Replay::to_bytes` writes, and `Replay::from_bytes` admits, the durable form of a provider's replay metadata, which an application keeps without knowing the provider's fields:

| Bytes | Value |
|---|---|
| 2 | the version, `1`, big-endian |
| 1 | the provider: `3` OpenAI's Responses, `2` Anthropic's Messages |
| 4 | the payload's length, big-endian |
| length | the replay value as compact JSON |

- **Bounds.** The payload is at most the document limits' bytes; the whole envelope at most that plus `REPLAY_HEADER_BYTES` (7), `replay_bytes`.
- **Admission.** An envelope or a payload past its bound is `Limit`; a missing or unknown version or provider tag is `Unsupported` (`replay-form`); a missing length, a short payload or bytes after it are `Invalid` (`replay`); malformed JSON is refused as a document is. Whether the replay fits the block and dialect it rides on is checked when a prompt uses it.
- **Version 1 is the only form;** a reader refuses any other.
