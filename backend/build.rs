use std::{env, path::Path};

fn main() -> Result<(), String> {
    // Without this, cargo does not notice new migration files.
    println!("cargo:rerun-if-changed=migrations");
    println!("cargo:rerun-if-changed=../frontend/dist");

    // Debug builds read the frontend from disk at runtime, so it may be missing there. A release
    // binary embeds it, and without this check it would silently ship without a user interface.
    let release = env::var("PROFILE").is_ok_and(|profile| profile == "release");
    if release && !Path::new("../frontend/dist/index.html").is_file() {
        return Err(
            "frontend/dist/index.html is missing. Run `npm ci && npm run build` in frontend/ first."
                .to_owned(),
        );
    }
    Ok(())
}
