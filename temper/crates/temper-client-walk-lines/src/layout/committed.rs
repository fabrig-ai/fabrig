//! Checks of journey sources (temper/docs/design/client/journey-walks.md, 6).

use std::{fs, io, path::Path};

pub const TUI_OVERLAY_REQUEST: &str = "TUI overlay.css holds a request; move its rules into the theme and empty it";

/// Check the overlay of a journeys root, distinguishing an unreadable overlay from a nonempty one.
pub fn overlay_is_empty(root: &Path) -> io::Result<bool> {
    fs::read(root.join("overlay.css")).map(|bytes| bytes.is_empty())
}

/// Check that each directory containing a walk also contains a nonblank description.
pub fn descriptions(root: &Path) -> Result<(), String> {
    for entry in fs::read_dir(root).map_err(|why| why.to_string())? {
        let entry = entry.map_err(|why| why.to_string())?;
        let path = entry.path();
        if entry.file_type().map_err(|why| why.to_string())?.is_dir()
            && path.join("walk").is_file()
            && !fs::read_to_string(path.join("README.md")).is_ok_and(|text| !text.trim().is_empty())
        {
            return Err(format!("{} needs a README.md holding its description", path.display()));
        }
    }
    Ok(())
}
