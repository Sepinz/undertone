//! Exports a project without the window: `make project.undertone film.mp4`,
//! or `make Calm film.mp4` for a built-in template.

use std::path::Path;
use std::sync::atomic::AtomicBool;
use undertone::{export::Export, model::templates, prepare::prepare_now, store};

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [from, to] = args.as_slice() else {
        anyhow::bail!("use: make <project or template> <file to write>");
    };
    let built_in = templates().into_iter().find(|(name, _, _)| name == from);
    let project = match built_in {
        Some((_, _, project)) => project,
        None => store::open(Path::new(from))?.0,
    };
    let prepared = prepare_now(&project);
    Export {
        project: &project,
        assets: &prepared.assets,
        target: Path::new(to),
        progress: &|_, _| {},
        cancel: &AtomicBool::new(false),
    }
    .run()
}
