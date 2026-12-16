//! Copy holdings declared by a work recipe (temper/docs/design/domain/ways/values.md, 1, and temper/docs/design/domain/ways/README.md, 6).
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
