//! Capture and check an offered exit against admitted project settings (temper/docs/design/domain/copies/offers.md, 2 and 3.1).
use super::{
    WorkSettings,
    resolution::{Selection, StartRecipe, charter_bindings, resolution_current},
};
use alloc::boxed::Box;
use jig_domain_contract::settings::Budgets;
use skein_lib::List;
use temper_engine_domain_forge as forge;
use temper_engine_domain_ways::{
    Resolved, WorkValues,
    work::{
        Refusal,
        accept::DelegateExit,
        offers::{self, Catalog, Origin, exits, landing_exit, select_exit},
    },
};
use temper_protocol_temper_dir::{self as method, ExitKind, Way, exit_kind};

#[derive(Debug)]
pub struct CapturedExit {
    pub offer: forge::OfferExit,
    pub start: CapturedStart,
}

#[derive(Debug)]
pub enum CapturedStart {
    Landing(Box<LandingExit>),
    Delegate(Box<DelegateExit>),
}

#[derive(Debug)]
pub struct LandingExit {
    pub way: Way,
    pub origin: Origin,
}

#[derive(Debug)]
pub enum ExitCheck {
    Ready(CapturedStart),
    Unread,
    Stale(Box<StaleExit>),
}

#[derive(Debug)]
pub struct StaleExit {
    pub reason: forge::LandRefusal,
    pub replacement: Option<forge::OfferExit>,
}

/// Project and deployment inputs for capture or re-resolution.
#[derive(Debug)]
pub struct OfferResolution<'a> {
    pub forge: &'a forge::Domain,
    pub settings: &'a WorkSettings,
    pub roster: Option<&'a jig_domain_contract::settings::Roster>,
    pub project: u32,
    pub person: u64,
    pub connector: u16,
    pub text_bytes: u32,
    pub budgets: Budgets,
}

impl OfferResolution<'_> {
    fn catalog(&self) -> Result<Catalog<'_>, Refusal> {
        offers::catalog(self.forge.home(self.project), self.forge.temper_in_force(self.project))
    }

    fn resolve(&self, selection: &Selection<'_>, values: &WorkValues) -> Result<Resolved, Refusal> {
        resolution_current(self.forge, self.settings, self.project, self.connector, self.text_bytes, selection, values)
    }

    /// Delivery, re-offering and accepting use the same project inputs.
    pub fn capture(
        &self,
        origin: Origin,
        way: Way,
        goals: Box<[forge::OfferGoal]>,
        at_base: bool,
        wake: bool,
    ) -> Result<CapturedExit, Refusal> {
        let offered_ways = match &origin.ways {
            Some(ways) => ways.offer.clone(),
            None => offers::names(&Catalog::Stock),
        };
        let (mut offer, start) = if exit_kind(&way) == Some(ExitKind::Landing) {
            let offer = self.capture_handed(&origin, &way, wake)?;
            (offer, CapturedStart::Landing(Box::new(LandingExit { way, origin })))
        } else {
            let mut landing = None;
            if method::lands_first(&way) {
                let landing_way = landing_exit(&self.catalog()?)?.ok_or(Refusal::Unread)?;
                if !at_base {
                    let captured = self.capture_handed(&origin, &landing_way, false)?;
                    landing =
                        Some(forge::OfferLanding { way: captured.way, recipe: captured.recipe, spend: captured.spend });
                }
            }
            let selection = Selection {
                person: self.person,
                start: StartRecipe::Way(way),
                origin,
                grant: None,
                roster: self.roster,
            };
            let resolved = self.resolve(&selection, &WorkValues::EMPTY)?;
            let StartRecipe::Way(way) = selection.start else { unreachable!("a delegate exit is a way") };
            let offer = match temper_engine_domain_ways::capture_delegate_exit(
                &way,
                &resolved,
                goals,
                landing,
                self.budgets,
                wake,
            ) {
                Ok(offer) => offer,
                Err(why) => return Err(Refusal::Unresolved(why)),
            };
            (offer, CapturedStart::Delegate(Box::new(DelegateExit { resolved, takes: way.takes })))
        };
        offer.offered_ways = offered_ways;
        Ok(CapturedExit { offer, start })
    }

    fn capture_handed(&self, origin: &Origin, way: &Way, wake: bool) -> Result<forge::OfferExit, Refusal> {
        let bindings = charter_bindings(self.settings, self.forge, self.project, origin.revision);
        let input = temper_engine_domain_ways::ChangeResolving {
            ways: origin.ways.as_deref(),
            stock: origin.ways.is_none(),
            values: &WorkValues::EMPTY,
            charters: bindings.names(),
        };
        match temper_engine_domain_ways::capture_landing_exit(
            &input,
            way,
            origin.revision,
            self.text_bytes,
            self.budgets,
            wake,
        ) {
            Ok(offer) => Ok(offer),
            Err(why) => Err(Refusal::Unresolved(why)),
        }
    }

    /// Re-read the current exit and compare the offer's pinned recipe and landing.
    #[must_use]
    pub fn check(&self, offer: &forge::CopyOffer) -> ExitCheck {
        let Some(way) = &offer.way else { return ExitCheck::Unread };
        let Ok(catalog) = self.catalog() else { return ExitCheck::Unread };
        let Ok(offered) = exits(&catalog) else { return ExitCheck::Unread };
        let at_base = offer.commit == offer.base;
        for exit in &offered {
            if &exit.name == way {
                let Ok(selected) = select_exit(&catalog, way) else { return ExitCheck::Unread };
                let origin = catalog.origin();
                let revision = origin.revision;
                let Ok(current) = self.capture(origin, selected, offer.goals.clone(), at_base, offer.wake) else {
                    return ExitCheck::Unread;
                };
                let same_work = current.offer.recipe == offer.recipe
                    && current.offer.recipe_digest == offer.recipe_digest
                    && current.offer.spend == offer.spend;
                if same_work && current.offer.landing == offer.landing {
                    return ExitCheck::Ready(current.start);
                }
                let mut changed_way = way;
                if same_work && let Some(landing) = current.offer.landing.as_ref().or(offer.landing.as_ref()) {
                    changed_way = &landing.way;
                }
                let reason = forge::LandRefusal::RecipeChanged {
                    way: changed_way.clone(),
                    offered_revision: offer.revision,
                    current_revision: revision,
                    again: None,
                };
                return ExitCheck::Stale(Box::new(StaleExit { reason, replacement: Some(current.offer) }));
            }
        }
        let mut names = List::with_capacity(u32::try_from(offered.len()).expect("bounded exits"));
        for exit in offered {
            names.push(exit.name).expect("one name per exit");
        }
        let current = if let Some(name) = offer.renamed_delegate() {
            match select_exit(&catalog, name) {
                Ok(current) if exit_kind(&current) == Some(ExitKind::Delegate) => Some(current),
                Ok(_) | Err(_) => None,
            }
        } else {
            None
        };
        let reason = forge::LandRefusal::WayNotExit { way: way.clone(), exits: names.into_boxed(), again: None };
        let replacement = if let Some(current) = current
            && let Ok(current) = self.capture(catalog.origin(), current, offer.goals.clone(), at_base, offer.wake)
        {
            Some(current.offer)
        } else {
            None
        };
        ExitCheck::Stale(Box::new(StaleExit { reason, replacement }))
    }
}
