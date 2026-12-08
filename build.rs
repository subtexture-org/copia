//! The page is compiled into copia-app, so it must be built first.

fn main() {
    println!("cargo:rerun-if-changed=web/dist");
    if !std::path::Path::new("web/dist/index.html").is_file() {
        eprintln!("\nweb/dist/index.html is missing: the page has not been built.");
        eprintln!("Build it first:  cd web && npm install && npm run build\n");
        std::process::exit(1);
    }
}
