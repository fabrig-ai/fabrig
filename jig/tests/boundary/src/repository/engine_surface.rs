//! Keep the production engine's surface closed (jig/docs/design/domain/engine/peers.md, 5.2).

use super::production;
use crate::{Files, manifest::source_files, names::engine_core_read};
use std::path::Path;
use syn::{Attribute, ImplItem, ItemImpl, ItemMod, ItemStruct, Meta, Type, Visibility, ext::IdentExt, visit::Visit};

fn test_predicate(meta: &Meta) -> bool {
    match meta {
        Meta::Path(path) => path.is_ident("test"),
        Meta::NameValue(_) => false,
        Meta::List(list) => {
            let Ok(predicates) =
                list.parse_args_with(syn::punctuated::Punctuated::<Meta, syn::Token![,]>::parse_terminated)
            else {
                return false;
            };
            // Every predicate in `any` must be test-only, but one in `all` is enough.
            (list.path.is_ident("any") && !predicates.is_empty() && predicates.iter().all(test_predicate))
                || (list.path.is_ident("all") && predicates.iter().any(test_predicate))
        }
    }
}

fn test_only(attributes: &[Attribute]) -> bool {
    attributes.iter().any(|attr| {
        attr.path().is_ident("cfg") && attr.parse_args::<Meta>().is_ok_and(|predicate| test_predicate(&predicate))
    })
}

#[derive(Default)]
struct EngineSurface {
    breaches: Vec<String>,
}

impl<'ast> Visit<'ast> for EngineSurface {
    fn visit_item_mod(&mut self, module: &'ast ItemMod) {
        if !test_only(&module.attrs) {
            syn::visit::visit_item_mod(self, module);
        }
    }

    fn visit_item_impl(&mut self, block: &'ast ItemImpl) {
        if block.trait_.is_some() || test_only(&block.attrs) {
            return;
        }
        let Type::Path(ty) = block.self_ty.as_ref() else { return };
        if ty.path.segments.last().is_none_or(|segment| segment.ident.unraw() != "Engine") {
            return;
        }
        for item in &block.items {
            if let ImplItem::Fn(method) = item
                && matches!(method.vis, Visibility::Public(_))
                && method.sig.ident.unraw() != "new"
                && !test_only(&method.attrs)
            {
                self.breaches.push(format!("public Engine method `{}`", method.sig.ident));
            }
        }
    }

    fn visit_item_struct(&mut self, item: &'ast ItemStruct) {
        if item.ident.unraw() != "Engine" || test_only(&item.attrs) {
            return;
        }
        for (index, field) in item.fields.iter().enumerate() {
            if matches!(field.vis, Visibility::Public(_)) && !test_only(&field.attrs) {
                let name = field.ident.as_ref().map_or_else(|| index.to_string(), ToString::to_string);
                self.breaches.push(format!("public Engine field `{name}`"));
            }
        }
    }
}

pub(crate) fn engine_surface_breaches(path: &Path, source: &str) -> Vec<String> {
    let source = syn::parse_file(source).unwrap_or_else(|why| panic!("{}: {why}", path.display()));
    let mut surface = EngineSurface::default();
    surface.visit_file(&source);
    surface.breaches.into_iter().map(|finding| format!("{}: {finding}", path.display())).collect()
}

pub fn production_engine_exposes_only_its_constructor(files: &Files<'_>) {
    let mut failures = Vec::new();
    for path in source_files(files, Path::new("jig/crates/jig-domain-core/src"), &[".rs"]) {
        if production(path) && !path.ends_with("tests.rs") {
            let source = files.text(path).expect("source is readable");
            if source.contains("Engine") {
                failures.extend(engine_surface_breaches(path, source));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
pub fn production_source_does_not_read_through_engine_core(files: &Files<'_>) {
    let mut failures = Vec::new();
    for path in source_files(files, Path::new(""), &[".rs"]) {
        if !production(path) || path.starts_with("jig/crates/jig-domain-core") || path.ends_with("tests.rs") {
            continue;
        }
        let source = files.text(path).expect("source is readable");
        if let Some(line) = engine_core_read(source) {
            failures.push(format!("{}:{line}: read through Engine::core", path.display()));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
