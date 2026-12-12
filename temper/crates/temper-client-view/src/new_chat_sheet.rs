//! The terminal-first sheet on Home and the short rail (temper/docs/design/client/pages/home-to-begin.md, 1).
use crate::{
    accounts,
    bindings::Bindings,
    look,
    words::{Word, Words},
};
use skein_lib::bytes;
use skein_ui::{Builder, Role, Run, Shortcut, phrases::Hole};
use temper_client_domain::{Address, Domain, pages::Act};

pub(crate) fn draw(
    b: &mut Builder,
    root: &Domain,
    w: &Words,
    bindings: &mut Bindings,
    accounts: &mut accounts::Bindings,
    project: u32,
    origin: Option<&[u8]>,
) {
    let Some(name) = crate::pages::project_name(root.pages().me(root.client()), project) else { return };
    let title = w.say(Word::BeginChatSheet, &[]);
    b.open(Role::Dialog);
    b.style(look::NEW_CHAT_SHEET);
    b.name(&title);
    crate::cards::text(b, Role::Heading { level: 2 }, &title);
    crate::cards::text(b, Role::Paragraph, &w.say(Word::BeginChatSheetLede, &[]));
    if let Some(deployment) = root.forge().deployment()
        && deployment.owned
    {
        crate::cards::text(b, Role::Paragraph, &w.say(Word::BeginChatSheetBox, &[]));
        b.open(Role::Paragraph);
        b.style(look::NEW_CHAT_PROMPT);
        b.open(Role::Text);
        b.style(look::NEW_CHAT_CARET);
        // The browser hides the decorative marker; the line client still prints its glyph.
        b.text(Run::Plain, "❯".as_bytes());
        b.close();
        b.open(Role::Text);
        b.style(look::NEW_CHAT_HINT);
        b.run(Run::Plain, b" ");
        b.run(Run::Plain, &w.say(Word::BeginChatPrompt, &[Hole::Name(name)]));
        b.close();
        b.close();
    } else {
        let command = match origin {
            Some(origin) if origin != b"http://127.0.0.1:8367" => bytes::concat(&[b"temper ", origin]),
            Some(_) | None => b"temper".as_slice().into(),
        };
        temper_client_view_parts::flow::command(b, root, w, accounts, &command, false);
    }
    b.open(Role::Slot);
    b.style(look::NEW_CHAT_FOOT);
    let browser = w.say(Word::BeginChatBrowser, &[]);
    crate::link(b, &browser, bindings.insert(Act::Go { address: Address::NewChat }));
    b.text(Run::Plain, &browser);
    b.close();
    b.open(Role::Button);
    b.name(&w.say(Word::BeginChatDone, &[]));
    b.bind(bindings.insert(Act::CloseNewChatSheet));
    b.shortcut(Shortcut::ESCAPE);
    b.close();
    b.close();
    b.close();
}
