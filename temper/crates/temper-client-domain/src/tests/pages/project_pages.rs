mod tasks;

use super::fixtures;
use jig_client::contract as c;
use skein_lib::List;

const OTHER: u32 = 2;
// The owner's project and OTHER are the fixture's two membership rows.
const PROJECT_ROWS: u32 = 2;

fn two_projects() -> c::Me {
    let mut me = fixtures::chats::me();
    let owner = me.projects.get(0).expect("first project").clone();
    let mut other = owner.clone();
    other.project = OTHER;
    other.name = fixtures::project(OTHER, b"other").name;
    me.projects = List::with_capacity(PROJECT_ROWS);
    me.projects.push(owner).expect("first");
    me.projects.push(other).expect("second");
    me
}
