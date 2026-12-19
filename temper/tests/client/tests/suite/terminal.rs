//! Print and read the joint world's terminal pages.
use jig_client_kit::harness::{ClientId, World};
use skein_ui_text::Print;
use temper_client_world::{app::Temper, fixtures, front::Joint};

type TerminalWorld = World<Temper, Joint>;

fn print(world: &TerminalWorld, client: ClientId, limits: &temper_client_domain::Limits) -> Print {
    let words = fixtures::phrasebooks(limits);
    let bounds = fixtures::view_bounds(limits, &words);
    let mut print = Print::new(&bounds.tree).expect("terminal print bounds");
    skein_ui_text::render(world.tree(client), b"temper", None, &mut print);
    print
}

pub fn printed(world: &TerminalWorld, client: ClientId, limits: &temper_client_domain::Limits) -> String {
    let print = print(world, client, limits);
    String::from_utf8(print.text.as_slice().to_vec()).expect("printed UTF-8")
}
