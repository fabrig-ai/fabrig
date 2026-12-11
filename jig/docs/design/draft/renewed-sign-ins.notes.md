# renewed-sign-ins: notes

The reasons beside [renewed-sign-ins.md](renewed-sign-ins.md).

- **The request, 2026-12-11:** `temper box connect` reported a sign-in
  expiring a day after it was made. The user asked that every sign-in
  last at least 14 days and be renewed for 14 more by use, "or perhaps
  once a day", leaving the mechanism to the draft: "just choose whatever
  is more elegant and in line with what we are already doing, the
  important thing is to offer a nice UX".
- **The user's ruling, 2026-12-11:** "your recs accepted", on the four
  open questions, each as recommended:
  - no ceiling of jig's for a sign-in in use; the browser's 400 days is
    the only one (`renewed-sign-ins.md`, section 5);
  - an asked link's sign-in renews as any, past its cap (`renewed-sign-ins.md`, section 3);
  - `people.sign_ins` stays 32 (`renewed-sign-ins.md`, section 8);
  - dev.fabrig.ai's seven-day override is its operator's to drop
    (`renewed-sign-ins.md`, section 2).
- **The draft's readings,** not the user's words:
  - *a step of a day:* "once a day" taken as the write's pace. The life
    is the lifetime plus the step, so that every use leaves at least the
    lifetime (`renewed-sign-ins.md`, section 3);
  - *the component asks, people decides:* the component already reads
    each credential's saved expiry, and people owns sign-ins and both
    their clocks (`renewed-sign-ins.md`, section 4);
  - *renewed at the credential's acceptance:* the one point every route
    passes. Traffic refused after it renews too, which grants nothing the
    credential's holder couldn't get with a valid request (`renewed-sign-ins.md`, section 4);
  - *retried by the component:* a renewal that met a busy engine is asked
    again without waiting for another exchange, so that a person's last
    use before a pause still counts (`renewed-sign-ins.md`, section 4);
  - *never shortened:* a renewal keeps a later saved expiry, so the
    secrets' expiry, written after people's, never passes it (`renewed-sign-ins.md`, section 3);
  - *a cookie that outlives its sign-in:* setting the cookie again at each
    renewal fails on a lost reply, a late reply over a newer sign-in, and
    a batch's head (`renewed-sign-ins.md`, section 5).
- **Weighed and not taken,** from the draft's two reviews of 2026-12-11:
  - *people checking every exchange,* so that only its expiry counts. It
    costs a round trip to the core on every request. Asking people only
    for a matching digest past its saved expiry repairs the one case it
    would fix, a crash between people's commit and the digest's keep
    (`renewed-sign-ins.md`, section 4);
  - *a restart sweep that reconciles expiries:* it would need a barrier
    before credentials are admitted, since the sweep runs in the
    background. The ask at a past expiry repairs the same crash at the
    sign-in's next use, with no change to the sweep;
  - *a due test by both clocks,* with people telling the component each
    monotonic deadline: a new protocol to cover a backward wall
    correction of a lifetime or more, a broken clock. A smaller one
    still leaves the ask before the monotonic deadline (`renewed-sign-ins.md`, section 3);
  - *holding the exchange until its renewal is durable,* so that a use
    counts only once renewed: a busy renewal would then fail requests.
    The component's own retry covers a busy engine. Only a crash between
    a due use's answer and people's commit loses a renewal, and the next
    use renews.
