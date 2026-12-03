fn main() {
    println!(
        "cargo:rustc-env=TARGET_TRIPLE={}",
        std::env::var("TARGET").unwrap()
    );

    // Branding: `productName` in tauri.conf.json is the single source of the
    // app name. Exposed to Rust as APP_NAME and APP_SLUG (for User-Agent).
    println!("cargo:rerun-if-changed=tauri.conf.json");
    let conf: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string("tauri.conf.json").unwrap()).unwrap();
    let name = conf["productName"]
        .as_str()
        .expect("productName")
        .to_string();
    let slug: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect::<String>()
        .split('-')
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    println!("cargo:rustc-env=APP_NAME={name}");
    println!("cargo:rustc-env=APP_SLUG={slug}");

    // Build-time preset (default settings + subscriptions), embedded via
    // include_str!. Source: $PICO_PRESET, else branding/defaults.json, else none.
    println!("cargo:rerun-if-env-changed=PICO_PRESET");
    println!("cargo:rerun-if-env-changed=PICO_BUILD");
    println!("cargo:rerun-if-changed=../branding/defaults.json");
    let preset = match std::env::var("PICO_PRESET").ok().filter(|s| !s.is_empty()) {
        Some(p) => Some(std::path::PathBuf::from(p)),
        None => Some(std::path::PathBuf::from("../branding/defaults.json")).filter(|p| p.exists()),
    };
    let json = match &preset {
        Some(p) => {
            println!("cargo:rerun-if-changed={}", p.display());
            let s = std::fs::read_to_string(p)
                .unwrap_or_else(|e| panic!("cannot read preset {}: {e}", p.display()));
            serde_json::from_str::<serde_json::Value>(&s)
                .unwrap_or_else(|e| panic!("preset {} is not valid JSON: {e}", p.display()));
            println!("cargo:warning=using preset {}", p.display());
            s
        }
        None => "{}".to_string(),
    };
    let out = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("preset.json");
    std::fs::write(out, json).unwrap();

    tauri_build::build()
}
