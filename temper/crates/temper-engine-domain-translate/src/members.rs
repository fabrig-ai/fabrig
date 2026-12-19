//! Copy holdings declared by a work recipe.
use jig_domain_core_vocabulary::tasks::Recipe;
use temper_engine_domain_forge as forge;

#[must_use]
pub fn holds_copy(connector: u16, recipe: &Recipe) -> bool {
    for symbol in &recipe.template.resources {
        if symbol.connector == connector && symbol.symbol == forge::COPY_SYMBOL {
            return true;
        }
    }
    false
}
