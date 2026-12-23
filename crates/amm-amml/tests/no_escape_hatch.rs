use std::path::{Path, PathBuf};

/// The workspace rule: a crate reaches the game and the game window only through `amml-api`. These tests scan every
/// crate's sources and manifests for the ways around it.
struct Workspace;

impl Workspace {
    const SOURCE_TOKENS: [&'static str; 10] = [
        "amml_sdk",
        "amml_msvc",
        "amml_game",
        "retour",
        "SetWindowLongPtr",
        "IDXGISwapChain",
        "ID3D12",
        "GetModuleHandle",
        "GetProcAddress",
        "amm_get_api",
    ];
    // the overlay draws on the D3D12 device and command list the loader lends
    const D3D12_CRATE: &'static str = "amm-overlay";
    const D3D12_TOKEN: &'static str = "ID3D12";
    // forbidden in every crate: the game's queue, and a device or swap chain of its own
    const D3D12_FORBIDDEN: [&'static str; 4] =
        ["ID3D12CommandQueue", "ExecuteCommandLists", "D3D12CreateDevice", "CreateSwapChain"];
    const MANIFEST_TOKENS: [&'static str; 4] = ["amml-sdk", "amml-msvc", "amml-game", "retour"];

    fn root() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..")
    }

    fn crates() -> Vec<PathBuf> {
        let mut crates: Vec<PathBuf> = std::fs::read_dir(Self::root().join("crates"))
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.join("Cargo.toml").is_file())
            .collect();
        crates.sort();
        crates
    }

    fn rust_files(dir: &Path, found: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                Self::rust_files(&path, found);
            } else if path.extension().is_some_and(|extension| extension == "rs") {
                found.push(path);
            }
        }
    }

    fn source_tokens(krate: &str) -> Vec<&'static str> {
        let mut tokens = Self::SOURCE_TOKENS.to_vec();
        tokens.push("transmute");
        tokens.extend(Self::D3D12_FORBIDDEN);
        if krate == Self::D3D12_CRATE {
            tokens.retain(|token| *token != Self::D3D12_TOKEN);
        }
        tokens
    }

    // `file:token` for each token that a line of `text` holds, outside a pure comment line.
    fn hits(file: &Path, text: &str, tokens: &[&str]) -> Vec<String> {
        let mut hits = Vec::new();
        for line in text.lines() {
            if line.trim_start().starts_with("//") {
                continue;
            }
            for token in tokens {
                if line.contains(token) {
                    hits.push(format!("{}: {token}", file.display()));
                }
            }
        }
        hits
    }
}

#[test]
fn no_crate_uses_a_game_escape_hatch() {
    let mut hits = Vec::new();
    for krate in Workspace::crates() {
        let tokens = Workspace::source_tokens(&krate.file_name().unwrap().to_string_lossy());
        let mut files = Vec::new();
        Workspace::rust_files(&krate.join("src"), &mut files);
        for file in files {
            let text = std::fs::read_to_string(&file).unwrap();
            hits.extend(Workspace::hits(&file, &text, &tokens));
        }
    }

    assert!(hits.is_empty(), "{hits:#?}");
}

#[test]
fn only_the_overlay_may_name_d3d12_and_never_the_queue() {
    let file = Path::new("lib.rs");
    let hits = |krate: &str, text: &str| Workspace::hits(file, text, &Workspace::source_tokens(krate));

    assert!(hits("amm-overlay", "list: ID3D12GraphicsCommandList,").is_empty());
    assert_eq!(hits("amm-ui", "list: ID3D12GraphicsCommandList,"), ["lib.rs: ID3D12"]);
    for text in ["ID3D12CommandQueue", "ExecuteCommandLists", "D3D12CreateDevice", "CreateSwapChain"] {
        assert_eq!(hits("amm-overlay", text), [format!("lib.rs: {text}")]);
    }
}

#[test]
fn the_queue_and_a_device_of_its_own_are_forbidden_in_every_crate() {
    let file = Path::new("lib.rs");

    for krate in Workspace::crates() {
        let name = krate.file_name().unwrap().to_string_lossy().into_owned();
        for text in ["ID3D12CommandQueue", "ExecuteCommandLists", "D3D12CreateDevice", "CreateSwapChain"] {
            let hits = Workspace::hits(file, text, &Workspace::source_tokens(&name));
            assert!(hits.contains(&format!("lib.rs: {text}")), "{name} may name {text}");
        }
    }
}

#[test]
fn no_crate_depends_on_the_v2_sdk() {
    let mut manifests: Vec<PathBuf> = Workspace::crates().iter().map(|krate| krate.join("Cargo.toml")).collect();
    manifests.push(Workspace::root().join("Cargo.toml"));
    let mut hits = Vec::new();
    for manifest in manifests {
        let text = std::fs::read_to_string(&manifest).unwrap();
        hits.extend(Workspace::hits(&manifest, &text, &Workspace::MANIFEST_TOKENS));
    }

    assert!(hits.is_empty(), "{hits:#?}");
}
