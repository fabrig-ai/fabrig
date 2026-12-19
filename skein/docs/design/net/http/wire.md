Contract: what skein's HTTP/1.1 server and client fix on the wire where RFC 9110 and RFC 9112 leave the choice to them, as a peer sees it; every client of a service built on `skein_http::server`, every server that `skein_http::client` calls, and other versions of both depend on it.

# HTTP/1.1 on the wire

What the RFCs require of either machine is theirs, not this document's.
The limits named here are each machine's `Limits`, which each service
configures: their values are the service's, and what passing one does
is this document's.

## The server

- **One request at a time.** The next request is read only once the
  response to the last is queued; pipelined requests wait unread.
- **The request line** is a method, a space, a target, a space and
  `HTTP/x.y`, exactly so: one that is not is rejected rather than
  repaired. The methods are GET, HEAD, POST, PUT, PATCH, DELETE and
  OPTIONS. A minor version past 1 is read as 1.1. Empty lines before
  the request line are skipped, within the head's limit. In absolute
  form the target's authority names the host; the server still checks
  `Host`.
- **A field** is a token, a colon with no whitespace before it, and a
  value with no control character but a tab. An obsolete fold, or
  whitespace before the first field, is rejected, not joined.
- **At the blank line:** one `Host` in HTTP/1.1, at most one in
  HTTP/1.0, and that one `uri-host [":" port]` (RFC 9110, 7.2), or
  empty. `Transfer-Encoding` is read only in HTTP/1.1 and only alone: in
  HTTP/1.0, or beside a `Content-Length`, it is faulty framing. Its
  codings end with `chunked`, given once, and hold no other.
  `Content-Length` is one length, however many times it is given.
  Neither: no body.
- **Errors are decided in a fixed order:** at a line, its length, then
  its bytes, then the room for one more field; at the request line, its
  form, then its version, then its method; at the blank line, the
  `Host`, the framing, then the length.
- **Each rejection is answered** with its status line, a `Date`,
  `Content-Length: 0` and `Connection: close`, and no body; then the
  connection ends.

  | What | Answer |
  |---|---|
  | a request line that is not one | 400 |
  | a request line that does not fit in what is left of the head | 414 |
  | another major version than HTTP/1 | 505 |
  | a method the server does not know | 501 |
  | a field line that is not a field, or a fold | 400 |
  | a head past `Limits::head` | 431 |
  | more than `Limits::headers` fields | 431 |
  | no `Host` in HTTP/1.1, more than one, or one that is not a host and a port | 400 |
  | framing that cannot be read | 400 |
  | a transfer coding other than `chunked` | 501 |
  | a body by length past `Limits::body` | 413 |

- **A chunked body is bounded as one by length is:** its chunks' data,
  in all, by `Limits::body`; its size lines' extensions, in all, by
  `Limits::head`, as each size line and the trailer section are.
  Extensions and trailers are dropped unread. Past the data's bound, at
  the size line that passes it and before that chunk's data, the
  request gets the 413 answer if no response was given and no 100
  (Continue) went; otherwise the connection closes unanswered. Past the
  extensions' bound, and for any other bad framing of a body (a size
  line that is not one, a chunk's data without its line ending, a
  trailer section past the head's bound), the connection closes
  unanswered.
- **A 100 (Continue),** `HTTP/1.1 100 Continue` and a blank line, goes
  for an HTTP/1.1 request with a body whose `Expect` lists
  `100-continue`, only when the service first reads or discards the
  body; a final response given first goes instead. An HTTP/1.0 client's
  expectation, and any other, is ignored.
- **Every head the server writes,** its answers included: `HTTP/1.1`
  whatever the request's version; the status and the standard's reason
  phrase for it, or none; a `Date`, an IMF-fixdate of the server's
  clock, in every head but a 100; the service's fields in order; the
  framing as the response says it, even to `HEAD`: `Content-Length` for
  a length, `Content-Length: 0` for no body but in a 204 or a 304,
  `Transfer-Encoding: chunked` for chunks; and `Connection: close` for a
  connection that does not persist, `Connection: keep-alive` for an
  HTTP/1.0 one that does. A service never writes `Content-Length`,
  `Transfer-Encoding`, `Connection` or `Date` itself, and the server
  writes no interim response but its 100.
- **A chunked response to HTTP/1.0** goes to the end of the stream
  instead, and the connection ends with it. Chunks carry no extension,
  and the last chunk no trailer section.
- **The connection is kept** when the request persists, the response did
  not ask to close and is not sent to the end of the stream, the request
  body was all read when the head was written, and the stream did not
  end. A response given before the request body is all read says
  `Connection: close` and gives up the rest of the body, unless the
  service discards the body: the head then waits for the body's end.

## The client

- **The request head** is the request line, ending `HTTP/1.1`; the
  caller's fields in order; then the client's own: `Content-Length` for
  a body, `Content-Length: 0` for a POST, PUT or PATCH without one, and
  `Connection: close` for a call that closes. Its methods are the
  server's. The caller gives `Host`, exactly once; a caller's
  `Content-Length`, `Transfer-Encoding` or `Connection`, a target that is
  empty or not visible ASCII, and a value with a control character but a
  tab are refused before anything is written.
- **A request body goes by length,** never in chunks, and at once: the
  client does not wait for a 100 (Continue), even when the caller sent
  `Expect: 100-continue`. A final response read before the body is all
  sent stops the upload, and the connection is not used again.
- **A response it reads:** a status line `HTTP/x.y`, a code from 100 to
  599, then nothing or a space and a reason; a minor version past 1 read
  as 1.1; lines ended by CRLF or LF alone; an obsolete fold joined to the
  last value with one space. Interim responses are skipped, and their
  heads count against `Limits::head` with the final one's. No body for a
  response to HEAD, a 204 or a 304, whatever its head says; chunked for
  `Transfer-Encoding: chunked`, alone, in HTTP/1.1; by length for
  `Content-Length`, one length however many times it is given; otherwise
  to the end of the stream. Chunk extensions and trailers are dropped
  unread.
- **A response it refuses,** ending the connection: a 101, as it never
  asks to switch protocols; `Transfer-Encoding` beside `Content-Length`;
  a coding other than `chunked`; chunked in HTTP/1.0; and a
  `Content-Length` that is not one length.
- **The connection carries another exchange** when the response
  persists, its body was framed by length or by chunks and read to its
  end or discarded, the call did not ask to close, and the upload was
  not stopped.
