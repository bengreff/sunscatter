//! The first fixture on the craft model's types (D136; module map step 3):
//! a two-part test rocket, a tank (LOX and RP-1 behind a common bulkhead,
//! a feed line, a pressure transducer, a harness) and an engine (two ball
//! valves and a controller) joined ring to ring, as RON files under
//! `craft_model/small/`. The start of rebuilding `craft::small::rocket`;
//! **not a design the game offers**, every value a test value (E).

use super::file::CraftFile;
use super::load::{load_craft, Library};
use std::path::{Path, PathBuf};

/// The fixture's library directory (`parts/`, `components/`, `designs/`)
/// and its craft file `craft.ron`.
pub fn dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("src/craft_model/small")
}

/// The fixture's types and designs. Panics if they do not load.
pub fn library() -> Library {
    Library::load(&dir()).unwrap_or_else(|e| panic!("{e}"))
}

/// The test rocket's craft file. Panics if it does not load.
pub fn rocket() -> CraftFile {
    load_craft(&dir().join("craft.ron")).unwrap_or_else(|e| panic!("{e}"))
}
