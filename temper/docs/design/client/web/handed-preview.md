# The handed HTML reader

A preview is a view of one numbered snapshot, not a site hosted by the chat. The trusted tab reads the same file Download would save. It shows a static projection of that file, not the agent's document executing on temper's origin.

## 1. Opening one snapshot

The link on a handed-file row (`../pages/chat/files.md`, 4) and a direct visit select the same reader by chat and file number (`addresses.md`, 1). The page GET serves the trusted bundle without reading the chat or the file (`serving.md`, 1). Sign in as a new browser tab (`sign-in.md`, 1); a copied link does not confer access. Signed out, offer the existing sign-in with a way back to this address. Select the reader before normal recording setup: neither the address setting nor the deployment meta may record its transport replies, even while signing in.

Over the guarded `/jig` exchange the reader asks the existing numbered download for the next piece (`../forge/files.md`, 3). Start without a copy line, with the browser's bound (`../pages/chat/files.md`, 5). On busy use Download's backoff and retry the same offset. Nothing, not even a title, is drawn from the answers until the reader has checked all metadata, offsets, lengths and the whole digest. Only then check the authoritative name for `.html` (ASCII case-insensitive), decode strict UTF-8 and prepare the static document (2). Download still saves the exact original bytes; preview never invokes Save.

A refusal, lost read, dropped piece or failed check discards the read. Report only what the answer establishes: no earlier name or partial content on refusal, no distinction between hidden and absent on unknown. Only a confirmed drop says the file is no longer kept. Explain a non-HTML number, malformed text, unsupported document or limit in the trusted page; never fall back to showing raw input.

File exchanges use no-store. No preview bytes in persistent storage, recordings or logs. On departure, including entry into the history cache, clear the child and filename title and invalidate outstanding reads and timers. Reload or history restoration authorizes and reads afresh before drawing. There is no lookup by name: a second handing of the same name has a different number; the first link keeps the first look, without a worker, while that snapshot is kept.

## 2. A static document

Parse the verified input without a browser document, stylesheet loader or any other request-capable parser. Construct a new document **only from allowed syntax**: ordinary text and structural HTML, class and id selectors, embedded style rules and style attributes for typography, colour and layout, including width-dependent media rules. Check each CSS property and its parsed values, including inside media rules. Retain neither unparsed stylesheet text nor arbitrary functions, imports, custom properties, URL-bearing values or at-rules. Emit text and attribute values escaped for their output context; nothing parsed as a text value becomes markup or style syntax on output.

Images are embedded raster data in approved image fields only. Check format, data length, dimensions and total decoded pixel budget before admitting an image; no SVG, external source or neighboring file. Bound nodes, nesting, selectors, declarations, parse work and output as well as input bytes. Discard active subtrees, handlers, navigation targets, form actions, base and refresh instructions. Unknown syntax cannot enable a feature: omit it where safely separable, otherwise refuse the document. Refuse on limit exhaustion rather than passing the unchecked remainder through.

Install only the resulting static document in a viewport-sized child with an **empty sandbox** and opaque origin. Its policy comes before the first projected node: deny by default, allow only the approved embedded styles and raster data, deny scripts, connections, forms, plugins and nested frames. No sandbox permissions for navigation, same origin, popups or downloads. The serving policy (`serving.md`, 1) must permit this child; a child cannot relax inherited policy. Nothing agent-authored is inserted into the trusted page's DOM. Set the tab title to the verified filename as text once the preview is ready. The child fills the tab without chat chrome or a toolbar, with natural scrolling, zoom and resize.

## 3. Checks

- Focused client checks follow a complete read into a static preview with no save, and drive busy, loss, drop between pieces, refusal after a piece, oversize, wrong metadata, offset, length or digest to no display. Check signed-out startup, disabled recording with both switches, no-store fetches, departure and stale replies. Keep Download's exact-byte save check.
- Focused viewer checks use supported layout, responsive rules and an embedded image; assert that only allowed syntax survives and that byte, structure, CSS and raster limits fail closed without requests. Check policy selection and cache revalidation with and without a capable bundle, beside ordinary and malformed addresses.
- In the browser story, a chat hands two visually distinct versions with the same name on successive turns. Leave the chat in place, open the older link in its own tab and resize and reload it: inline CSS responds, the embedded image draws and the first look remains. The second link shows the other look. Observe isolation in the browser: no script execution, navigation or resource requests from the mockup. A denied read and one no longer kept draw no preview, including on return from history. Write and compile the browser story with the implementation; run it in the browser tier after landing.

## 4. Later

No interactive prototypes, linked assets, bundles, live workspace view or other preview formats.
