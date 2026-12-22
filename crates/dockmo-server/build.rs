//! Embeds the built web apps (web/dist/panel and web/dist/admin) into the
//! binary. If they haven't been built yet, a small placeholder page is
//! embedded instead so `cargo build` still works; run `npm run build` in
//! web/ first for the real UI.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

fn walk(dir: &Path, base: &Path, out: &mut Vec<(String, PathBuf)>) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<_> = rd.flatten().collect();
    entries.sort_by_key(|e| e.path());
    for e in entries {
        let p = e.path();
        if p.is_dir() {
            walk(&p, base, out);
        } else {
            let rel = p
                .strip_prefix(base)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            out.push((format!("/{rel}"), p));
        }
    }
}

fn main() {
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let dist = manifest.join("../../web/dist");
    println!("cargo:rerun-if-changed={}", dist.display());
    let out_dir = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let mut code = String::new();
    for app in ["panel", "admin"] {
        let base = dist.join(app);
        println!("cargo:rerun-if-changed={}", base.display());
        let mut files = Vec::new();
        walk(&base, &base, &mut files);
        if files.is_empty() {
            let placeholder = out_dir.join(format!("{app}-placeholder.html"));
            std::fs::write(
                &placeholder,
                format!(
                    "<!doctype html><meta charset=utf-8><title>Dockmo</title>\
                     <p>The Dockmo {app} UI was not built into this binary. \
                     Run <code>npm ci &amp;&amp; npm run build</code> in <code>web/</code>, then rebuild.</p>"
                ),
            )
            .unwrap();
            files.push(("/index.html".into(), placeholder));
        }
        for (_, p) in &files {
            println!("cargo:rerun-if-changed={}", p.display());
        }
        writeln!(
            code,
            "pub static {}: &[(&str, &[u8])] = &[",
            app.to_uppercase()
        )
        .unwrap();
        for (route, path) in files {
            writeln!(
                code,
                "    ({route:?}, include_bytes!({:?})),",
                path.display().to_string()
            )
            .unwrap();
        }
        writeln!(code, "];").unwrap();
    }
    std::fs::write(out_dir.join("assets.rs"), code).unwrap();
}
