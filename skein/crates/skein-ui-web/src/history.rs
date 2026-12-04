//! Paths and entry scroll, independent of the application's codec (ui/web/README.md, 7).
#[cfg(target_arch = "wasm32")]
pub mod web;

#[derive(Default)]
pub struct History {
    restore: Option<(f64, f64)>,
}
impl History {
    #[must_use]
    pub fn gone_to(&mut self, path: &[u8], scroll: (f64, f64)) -> Box<[u8]> {
        self.restore = Some(scroll);
        path.into()
    }
    /// A first show starts a client; only a kept document returns to its entry.
    #[must_use]
    pub fn shown(&mut self, path: &[u8], persisted: bool) -> Option<Box<[u8]>> {
        if !persisted {
            return None;
        }
        self.restore = None;
        Some(path.into())
    }
    /// Checkpoint the visible position in the active entry instead of restoring it.
    #[must_use]
    pub fn keep(&mut self, visible: (f64, f64)) -> (f64, f64) {
        self.restore = None;
        visible
    }

    /// Save visible scroll only when it belongs to a laid-out entry.
    #[must_use]
    pub fn checkpoint(&self, visible: (f64, f64)) -> Option<(f64, f64)> {
        if self.restore.is_some() { None } else { Some(visible) }
    }

    /// Canonicalizing a path keeps its entry; pushing a path leaves it.
    #[must_use]
    pub fn writing(&mut self, replace: bool, visible: (f64, f64)) -> (f64, f64) {
        if replace { self.restore } else { self.restore.take() }.unwrap_or(visible)
    }

    pub fn take_scroll(&mut self, ready: bool) -> Option<(f64, f64)> {
        if ready { self.restore.take() } else { None }
    }
}
