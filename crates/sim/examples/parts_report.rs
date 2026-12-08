//! The parts catalogue's mass breakdown (brief-parts step 4): builds a craft
//! of `data/craft_model/craft/` (default: the generic small launcher) and
//! prints every part's dry mass by piece and component, with the law that
//! gave each, then each group's and the total.
//!
//! `cargo run -p sim --example parts_report [-- <craft name>]`

use sim::craft_model::{build::build, catalogue, param::Levels};

fn main() {
    let name = std::env::args().nth(1).unwrap_or_else(|| "small-launcher".into());
    let file = catalogue::craft(&name);
    match build(&file, &catalogue::library(), &Levels::Sandbox) {
        Ok(b) => print!("{}", catalogue::report(&b, &file)),
        Err(errors) => {
            for e in errors {
                eprintln!("{e}");
            }
            std::process::exit(1);
        }
    }
}
