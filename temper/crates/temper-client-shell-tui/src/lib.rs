//! The TUI's host and its loop (temper/docs/design/client/tui/host.md, 1, and temper/docs/design/client/tui/README.md, 4).
#![forbid(unsafe_code)]

pub mod host;
pub mod journey;
pub mod limits;
pub mod loopback;
pub mod opener;
pub mod run;
pub mod start;

#[doc(hidden)]
pub mod testing {
    pub use crate::run::testing::save;
    pub use crate::start::testing::origin;
    pub mod quit;

    #[cfg(test)]
    pub(crate) fn stock_fixture() -> &'static crate::limits::Checked {
        use std::sync::OnceLock;
        static STOCK: OnceLock<crate::limits::Checked> = OnceLock::new();
        STOCK.get_or_init(crate::limits::Checked::stock)
    }

    /// The signed-host fixture accounts for its TUI tree alone, not the shared view's tree.
    #[cfg(test)]
    pub(crate) fn signed_view() -> skein_ui::Limits {
        use std::sync::OnceLock;
        static VIEW: OnceLock<skein_ui::Limits> = OnceLock::new();
        *VIEW.get_or_init(|| {
            let native = &stock_fixture().limits().native;
            temper_client_tui::limits(&native.client, &skein_ui::Limits::EMPTY, crate::limits::LINK)
                .expect("signed fixture tree fits")
        })
    }

    #[cfg(test)]
    pub(crate) const HOST_MOST: skein_ui_screen::Size = skein_ui_screen::Size { columns: 120, rows: 40 };

    /// Each host owns an initially blank frame; the fixture fills each common size once.
    #[cfg(test)]
    pub(crate) fn blank_frame(most: skein_ui_screen::Size) -> skein_ui_screen::Frame {
        use skein_ui_screen::Frame;
        use std::sync::OnceLock;
        static HOST: OnceLock<Frame> = OnceLock::new();
        static STOCK: OnceLock<Frame> = OnceLock::new();
        let blank = if most == HOST_MOST {
            &HOST
        } else if most == crate::limits::MOST {
            &STOCK
        } else {
            return Frame::new(most);
        };
        blank.get_or_init(|| Frame::new(most)).clone()
    }

    pub(crate) fn stock() -> crate::limits::Checked {
        #[cfg(test)]
        {
            stock_fixture().clone()
        }
        #[cfg(not(test))]
        {
            crate::limits::Checked::stock()
        }
    }
}
