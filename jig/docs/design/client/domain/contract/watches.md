Contract: the subjects a party's client watches on jig's engine, how their documents are delivered, and a run's live text; applications' clients and their live pages depend on it.

# Watches

A watch follows one subject and is delivered its document as it changes, on the client's one stream. Its records are the client wire's `Open`, `Subject`, `StreamEvent`, `Delivery`, `Unchanged`, `StreamText`, `WatchEnded` and `WatchEnd`, in [`client-v45.schema`](../../../../../crates/jig-client-protocol-wire/schema/client-v45.schema). The documents are [`documents.md`](documents.md); the area's map is [`README.md`](README.md).

## Subjects

- **`me`:** the party's own, always; every stream watches it from its opening, its first value in the stream's hello.
- **`task{n}`**, **`tree{root}`** (a task's live subtree within a window), **`chips`** (a bounded set of tasks the client names, as chips): a party who may see each.
- **`inbox`:** the party's own, across projects or in the one it names, within a window, each row with its card and parts ([`cards.md`](cards.md)); naming a project needs a role in it.
- **`tasks{query}`:** the live task lines a task query selects ([`reads.md`](reads.md)), in its order, within the window, saying whether there are more: a party with a role in the project it names; a query naming no project, only for tasks whose requester the party is. A cut project query carries `live_tail`, a digest of the omitted live tasks' numbers and phase classes in order, so a change past the window still moves the watch.
- **`summary{project}`:** the project's summary, whole, never windowed: a party with a role in the project.
- **`run{n}`:** a task's live run (below): a party who may see the task.
- **`deployment`**, **`settings`:** a party with a deployment role; a project's settings items, a party with a role there.
- **`accounts`:** the party's own accounts, always.
- **`terminal{n}`:** a terminal the client lends for a program's login, `n` the client's own number for it: the login asked of it while one is under way. The watch is the offer.
- **An application's subject,** naming its owner, its scope and its window: a party the scope admits; what of it they may see, its owner's connector says.

Every other object a client shows (a proposal, an escalation, a question, a person task, a result, a task's activity, a project, a note) is read, and read again when a watch that names it says it moved. A committed turn does not change, so it is read once.

## Level-triggered

- **A delivery is a whole document:** the subject's current state within the watch's window, made when the delivery is made, not when the change happened, and held until every commit it reflects is durable.
- **One delivery in flight per watch.** A change while one is in flight marks the watch changed; once the client has taken it, the next is made from the state as it is then. Changes in between are coalesced, never queued.
- **Nothing is missed:** the next delivery has every change. A slow client sees fewer deliveries; the engine keeps per watch a mark, a window and digests, never a backlog.
- **Equal is not sent:** each delivery carries the digest of its document. A delivery made equal to the one the client last took is not sent, and counts as taken.
- **Reopened naming what it holds:** a watch opened again may name the digest of the document the client holds. It is admitted afresh; its first delivery is `Unchanged` where the document made now has that digest, and the whole document otherwise.
- **A project's summary is shared and paced:** one snapshot for every watch of it, made at once after a quiet spell and at most once every two seconds while marks keep coming, so its counts don't flicker.
- **The first delivery** is the subject's document when the watch is admitted. A task or tree whose root has ended is delivered its retained document once, and the watch then ends as its subject ended; retained facts missing or hidden end it without a delivery. No other ended subject is watched.
- **What marks a watch changed:** a decision's commit names the tasks, projects and parties it touched. A task touched marks its own watches, every tree along its lineage, chips naming it, every task query whose keys it matched before or matches after, and its project's summary where its count moves; an output record kept marks its task's watches alone. A party's entries, role or pool touched mark their inbox and `me`; a project's name, policy, members or roles mark the `me` of its parties. An account's sources, states, order or uses, a program's login on a host, a host coming or going, and a sign-in or check begun or ended mark the `accounts` of the parties concerned, the `deployment`, and their `me`. A connector marks its own subjects through the root.

## Admission and ending

- **Admitted** against the party's sign-in, what they may see, and the watches the engine allows per party, per stream and in all; past them it is refused busy, and the client opens it again after a backoff. A deployment allows each party at least the watches one client opens at its limit.
- **A window past the engine's bounds is clamped** at admission, never refused: each delivery says there is more as its document does.
- **A document the engine cannot make within its bounds** for any window is refused unknown at admission. A delivery that cannot be made, translated or encoded ends that watch alone; `me`'s ends the stream.
- **An application's subject** is admitted on what the core holds: the sign-in, the party's role in the scope, and the views' limits. The connector, asked for the document, judges the rest and answers unknown or not allowed.
- **Ended,** each saying why (`WatchEnd`): closed by the client; unknown; not allowed, the party may no longer see it; busy; its subject ended; signed out; the engine stopping; or its owner's version not served.

## A run's live text

- **The one stream of text:** what a run writes before its turn commits is not state the engine keeps, but a person reads it as it comes. Its deliveries decide nothing and follow no commit; they are marked provisional.
- **The run's document** (`RunState`): its attempt, its last committed turn, the turn being written (named by its attempt, its number and its completion's retry, with its text so far), the call it is making and the call being written, within a bound on bytes. A call of the application's private tools carries its input to the task's requester alone; every other follower is sent its tool and no input.
- **Read from an offset:** each `StreamText` carries the turn's name, the text after the offset the client has, and the offset it ends at. A new turn or retry starts at zero under its own name; a later retry replaces the earlier ones of its turn.
- **Committed turns are not in it:** a committed turn reaches the client through its task's activity, read once the task's document says the activity moved.
- **Past its bound,** the text is cut from its start, at a character's boundary, saying so; the committed turn has it all.
- **The watch follows the task,** not one attempt. The text and the call being written come only from hosts that hand them up.

## An application's scopes and windows

- **Scopes:** an application's request, read or subject names a project, admitted on the party's role in it; the deployment, on their deployment role; or the party's own, on the credential alone, the core naming the party from the sign-in. The connector judges what any scope shows.
- **Windows:** an application's watches and reads carry a window of bounded rows and bytes at the cursor its owner gave, clamped as jig's are before its connector is asked.
