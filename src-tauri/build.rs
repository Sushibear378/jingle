use std::fs;
use std::path::Path;

fn main() {
    // Load .env from the workspace root and expose its keys as compile-time
    // env vars accessible via env!(). The OAuth client_id/secret are baked
    // into the binary this way.
    let env_path = Path::new("../.env");
    if let Ok(content) = fs::read_to_string(env_path) {
        for line in content.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some((k, v)) = line.split_once('=') {
                println!("cargo:rustc-env={}={}", k.trim(), v.trim());
            }
        }
        println!("cargo:rerun-if-changed=../.env");
    }

    tauri_build::build()
}
