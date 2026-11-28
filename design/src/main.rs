//! Writes every file made from the design tokens (`make tokens`).

use std::path::Path;

use imkitchen_design::{Tokens, outputs};

fn main() -> std::io::Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    for output in outputs(&Tokens::load()) {
        let path = root.join(output.path);
        if std::fs::read_to_string(&path).is_ok_and(|current| current == output.content) {
            continue;
        }
        std::fs::write(&path, output.content)?;
        println!("wrote {}", output.path);
    }
    Ok(())
}
