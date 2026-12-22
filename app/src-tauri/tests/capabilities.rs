//! Guards issue #5's "minimal capabilities": no shell, no HTTP, no filesystem plugin, strict CSP.

fn json(file: &str) -> serde_json::Value {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(file);
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

#[test]
fn only_core_default_permission() {
    let cap = json("capabilities/default.json");
    assert_eq!(cap["permissions"], serde_json::json!(["core:default"]));
}

#[test]
fn no_plugins_and_strict_csp() {
    let conf = json("tauri.conf.json");
    let plugins = &conf["plugins"];
    assert!(
        plugins.is_null() || plugins.as_object().unwrap().is_empty(),
        "plugins: {plugins}"
    );
    let csp = conf["app"]["security"]["csp"]
        .as_str()
        .expect("a CSP is set");
    assert!(csp.contains("default-src 'self'"), "csp: {csp}");
    // Tauri's own channel to the Rust core (never the network); without it pictures travel as text.
    let csp = csp.replace(" http://ipc.localhost;", ";");
    assert!(
        !csp.contains("http:") && !csp.contains("https:") && !csp.contains('*'),
        "csp: {csp}"
    );
}

#[test]
fn no_network_or_shell_crates() {
    let manifest =
        std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml")).unwrap();
    for banned in [
        "tauri-plugin-shell",
        "tauri-plugin-http",
        "tauri-plugin-fs",
        "reqwest",
    ] {
        assert!(
            !manifest.contains(banned),
            "{banned} must not be a dependency"
        );
    }
}

#[test]
fn webview_background_networking_is_off() {
    let conf = json("tauri.conf.json");
    let args = conf["app"]["windows"][0]["additionalBrowserArgs"]
        .as_str()
        .unwrap_or("");
    for flag in [
        "--disable-background-networking",
        "--disable-component-update",
        "--no-pings",
        // Tauri's own defaults, which setting additionalBrowserArgs replaces:
        "msWebOOUI",
        "msPdfOOUI",
        "msSmartScreenProtection",
    ] {
        assert!(
            args.contains(flag),
            "additionalBrowserArgs is missing {flag}: {args:?}"
        );
    }
}
