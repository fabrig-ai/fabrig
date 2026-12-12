//! The rail's parts and the phone's tabs (temper/docs/design/client/view-navigation.md,
//! 1, The rail's parts and On a phone).
use crate::Address;
use crate::pages::Root;
use skein_lib::Wall;

/// What the rail's parts are decided from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "the need count, Ask, To begin and across-projects are independent facts"
)]
pub struct Facts {
    pub projects: u32,
    pub needs: u32,
    pub needs_cut: bool,
    pub members: Option<u32>,
    pub standing_roles: Option<u32>,
    pub asking: bool,
    pub beginning: bool,
    pub across: bool,
}

/// What the rail and the tab bar show.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[expect(clippy::struct_excessive_bools, reason = "one switch per part of the rail")]
pub struct Parts {
    pub all_projects: bool,
    pub needs_you: bool,
    pub work: bool,
    pub count: u32,
    pub cut: bool,
    pub team: bool,
    pub ask: bool,
    pub how: bool,
    pub new: New,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum New {
    Chat,
    Change,
}

#[must_use]
pub fn parts(facts: &Facts) -> Parts {
    let members = match facts.members {
        Some(members) => members >= 2,
        None => false,
    };
    let standing_roles = match facts.standing_roles {
        Some(roles) => roles >= 1,
        None => false,
    };
    Parts {
        all_projects: facts.projects >= 2,
        needs_you: !facts.beginning,
        work: !facts.across && !facts.beginning,
        count: facts.needs,
        cut: facts.needs_cut,
        team: !facts.beginning && (members || standing_roles),
        ask: facts.asking,
        how: true,
        new: if facts.beginning { New::Chat } else { New::Change },
    }
}

/// The phone's tab bar, one pure function over the rail's parts
/// (temper/docs/design/client/view-navigation.md, 1, On a phone). "Home" always
/// shows, first; the others in this order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[expect(clippy::struct_excessive_bools, reason = "tab visibility and the needs count cut are independent facts")]
pub struct Tabs {
    /// "Needs", while the rail's "Needs you" shows.
    pub needs: bool,
    /// Its count, drawn after "Needs" while more than zero, and "+" while cut.
    pub count: u32,
    pub cut: bool,
    /// "Chats", while the rail's "Work" shows.
    pub chats: bool,
    /// "Ask", while the rail's "Ask temper" shows.
    pub ask: bool,
    /// "Deployment", while the rail is in To begin.
    pub deployment: bool,
}

#[must_use]
pub fn tabs(parts: &Parts) -> Tabs {
    Tabs {
        needs: parts.needs_you,
        count: parts.count,
        cut: parts.cut,
        chats: parts.work,
        ask: parts.ask,
        deployment: parts.new == New::Chat,
    }
}

#[must_use]
#[expect(clippy::useless_conversion, reason = "the rail's contract requires a saturating project-count conversion")]
pub fn facts(root: &dyn Root, project: u32, wall: Wall) -> Facts {
    let (projects, asking) = match root.pages().me(root.client()) {
        Some(me) => (
            u32::try_from(me.projects.len()).unwrap_or(u32::MAX),
            jig_client::shapes::template(me, project, super::chats::ASKING_TEMPLATE).is_some(),
        ),
        None => (0, false),
    };
    let across = across(root);
    let needs = if across {
        root.pages().needs().count_across(root.client(), root.forge().approvals())
    } else {
        count(root, project)
    };
    Facts {
        projects,
        needs: needs.count,
        needs_cut: needs.cut,
        members: super::team::people(root, project),
        standing_roles: super::team::standing_roles(root, project),
        asking,
        beginning: super::home::beginning(root, project, wall),
        across,
    }
}

/// One project's needs for both views (temper/docs/design/client/pages/needs-you-state.md, 1).
#[must_use]
pub fn count(root: &dyn Root, project: u32) -> super::needs::Count {
    let client = root.client();
    if let Some(document) = client.document(super::needs::handle())
        && document.too_large.is_some()
    {
        return super::needs::Count::default();
    }
    let pages = root.pages();
    let session = pages.needs();
    let approvals = root.forge().approvals();
    if let Some(inbox) = pages.inbox()
        && inbox.filter.project == Some(project)
        && inbox.filter.kind.is_none()
        && inbox.filter.goal.is_none()
    {
        if inbox.too_large(client).is_some() {
            return super::needs::Count::default();
        }
        if inbox.known()
            && let super::home::Needs::Count { count, cut, .. } = session.counted(inbox, approvals)
        {
            return super::needs::Count { count, cut };
        }
    }
    if pages.address() == &(Address::Home { project }) {
        if session.project_too_large(client, project).is_some() {
            return super::needs::Count::default();
        }
        if let Some(count) = session.project_count(client, approvals, project) {
            return count;
        }
    }
    session.count(client, approvals, project)
}

/// Whether the page is one across projects.
#[must_use]
pub fn across(root: &dyn Root) -> bool {
    root.pages().address() == &Address::AllHome
        || if let Some(filter) = root.pages().address().inbox_filter() { filter.project.is_none() } else { false }
}

/// Home reached from the browser's root and marks (client/web/addresses.md, 1).
#[must_use]
pub fn root_home(me: Option<&jig_client::contract::Me>) -> Address {
    if let Some(me) = me
        && me.projects.len() == 1
        && let Some(project) = me.projects.as_slice().first()
    {
        Address::Home { project: project.project }
    } else {
        Address::AllHome
    }
}
