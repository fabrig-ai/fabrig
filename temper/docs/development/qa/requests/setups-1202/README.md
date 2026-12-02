# QA's setups waiting to move into temper-qa-tool

Four setups QA's passes made, kept here as documents until a goal moves each into `temper/crates/temper-qa-tool/setups/` and removes this directory:

- `chat-documents-revise/` (pass 57): a chat in its own copy writes its plan in its documents and a note in its copy, delivers its offer, then revises the plan at a second message.
- `chat-documents-landed/` (pass 57): from chat-documents-revise, the person accepts the offer and the chat's copy lands, its documents kept.
- `b0-home-unseen/` (pass 60): from b0-plan, the CSV goal lands while the person is away, and Home says so when they look again.
- `so-signed/` (pass 64): from ctl-hello, a change bringing `.temper/ci.toml` waits on the owners' sign-off, which the person gives, and lands.

QA's names for these in its write-ups keep a plan file's name as it was; here it reads "its plan file, copy-plan", since this repository's citation check reads the file name as a link.
