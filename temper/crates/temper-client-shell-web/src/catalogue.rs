//! The catalogue's horizontal tabs (temper/docs/design/client/pages/settings-workflow.md, 1).

#[cfg(any(test, target_arch = "wasm32"))]
fn destination(key: &str, at: u32, count: u32) -> Option<u32> {
    let last = count.checked_sub(1)?;
    if at > last {
        return None;
    }
    match key {
        "ArrowLeft" => Some(at.checked_sub(1).unwrap_or(last)),
        "ArrowRight" => {
            if at == last {
                Some(0)
            } else {
                at.checked_add(1)
            }
        }
        "Home" => Some(0),
        "End" => Some(last),
        _ => None,
    }
}

#[cfg(target_arch = "wasm32")]
const LIST: &str = ".temper-catalogue-tabs[role=tablist]";
#[cfg(target_arch = "wasm32")]
const TAB: &str = ".temper-catalogue-tab[role=tab]";

#[cfg(target_arch = "wasm32")]
pub fn install(document: &web_sys::Document) {
    use wasm_bindgen::{JsCast, closure::Closure};
    let listener = Closure::<dyn Fn(web_sys::KeyboardEvent)>::new(|event| on_key(&event));
    document
        .add_event_listener_with_callback_and_bool("keydown", listener.as_ref().unchecked_ref(), true)
        .expect("catalogue tab keys listener");
    listener.forget();
}

#[cfg(target_arch = "wasm32")]
fn on_key(event: &web_sys::KeyboardEvent) {
    use wasm_bindgen::JsCast;
    if event.default_prevented()
        || event.is_composing()
        || event.alt_key()
        || event.ctrl_key()
        || event.meta_key()
        || event.shift_key()
    {
        return;
    }
    let Some(target) = event.target().and_then(|target| target.dyn_into::<web_sys::Element>().ok()) else { return };
    let Some(tab) = target.closest(TAB).expect("catalogue tab selector") else { return };
    let Some(list) = tab.closest(LIST).expect("catalogue tab list selector") else { return };
    let tabs = list.query_selector_all(TAB).expect("catalogue tabs selector");
    let Some(at) = (0..tabs.length()).find(|&at| tab.is_same_node(tabs.item(at).as_ref())) else { return };
    let Some(to) = destination(&event.key(), at, tabs.length()) else { return };
    let Some(next) = tabs.item(to).and_then(|node| node.dyn_into::<web_sys::HtmlElement>().ok()) else { return };
    event.prevent_default();
    event.stop_propagation();
    // The usual semantic tab binding selects the way by name. No other tab list gets these keys.
    next.focus().expect("catalogue tab focus");
    next.click();
}

#[cfg(target_arch = "wasm32")]
pub fn patched(document: &web_sys::Document, had_tab_focus: bool) {
    use wasm_bindgen::JsCast;
    if let Some(list) = document.query_selector(LIST).expect("catalogue tab list selector") {
        list.set_attribute("aria-orientation", "horizontal").expect("catalogue tab orientation");
        let tabs = list.query_selector_all(TAB).expect("catalogue tabs selector");
        let active = document.active_element();
        let lost_focus = had_tab_focus && !has_tab_focus(document) && active == document.body().map(Into::into);
        for at in 0..tabs.length() {
            let Some(tab) = tabs.item(at).and_then(|node| node.dyn_into::<web_sys::HtmlElement>().ok()) else {
                continue;
            };
            let selected = tab.matches(".temper-catalogue-selected").expect("selected catalogue tab selector");
            tab.set_attribute("aria-selected", if selected { "true" } else { "false" }).expect("catalogue selection");
            tab.set_tab_index(if selected { 0 } else { -1 });
            // A live watch can remove a focused way. Bring focus to its replacement, not the top of the page.
            if selected && lost_focus {
                tab.focus().expect("focus the remaining catalogue tab");
            }
        }
    }
    if let Some(button) = document
        .query_selector(".temper-catalogue-quiet[title]:not(.temper-catalogue-guard)")
        .expect("old catalogue guard selector")
    {
        button.remove_attribute("title").expect("remove old removal help");
    }
    if let Some(button) = document.query_selector("button.temper-catalogue-guard").expect("catalogue guard selector")
        && let Some(reason) = button.get_attribute("aria-describedby").and_then(|id| document.get_element_by_id(&id))
        && let Some(words) = reason.text_content()
    {
        button.set_attribute("title", &words).expect("catalogue removal help");
    }
}

#[cfg(target_arch = "wasm32")]
pub fn has_tab_focus(document: &web_sys::Document) -> bool {
    document.active_element().is_some_and(|active| active.matches(TAB).expect("catalogue tab selector"))
}

#[cfg(test)]
mod tests {
    use super::destination;
    use temper_client_view::look::{CATALOGUE_SELECTED, CATALOGUE_TAB, CATALOGUE_TABS, NAMES};

    #[test]
    fn catalogue_keys_walk_wrap_and_jump_without_claiming_other_keys() {
        for (style, token, selector) in [
            (CATALOGUE_TABS, 1021, b"temper-catalogue-tabs".as_slice()),
            (CATALOGUE_TAB, 1022, b"temper-catalogue-tab".as_slice()),
            (CATALOGUE_SELECTED, 1023, b"temper-catalogue-selected".as_slice()),
        ] {
            assert_eq!(style.token, token);
            assert_eq!(NAMES.style(style), Some(selector));
        }
        for (key, at, count, to) in [
            ("ArrowRight", 1, 3, Some(2)),
            ("ArrowRight", 2, 3, Some(0)),
            ("ArrowLeft", 1, 3, Some(0)),
            ("ArrowLeft", 0, 3, Some(2)),
            ("Home", 1, 3, Some(0)),
            ("End", 1, 3, Some(2)),
            ("ArrowUp", 1, 3, None),
            ("ArrowDown", 1, 3, None),
            ("Tab", 1, 3, None),
            ("Home", 0, 0, None),
        ] {
            assert_eq!(destination(key, at, count), to, "{key} from {at} of {count}");
        }
    }
}
