use std::fs;
use std::path::PathBuf;

fn read_repo(relative: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(relative);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("read {relative}: {error}"))
}

fn without_comments(source: &str) -> String {
    source
        .lines()
        .filter(|line| !line.trim().starts_with('#'))
        .collect::<Vec<_>>()
        .join("\n")
}

fn package_version(manifest: &str) -> &str {
    manifest
        .lines()
        .find_map(|line| line.strip_prefix("version = \""))
        .and_then(|rest| rest.strip_suffix('"'))
        .unwrap_or_else(|| panic!("package version missing:\n{manifest}"))
}

#[test]
// req:distribution-001
fn req_distribution_001_version_files_and_publishable_crate() {
    let cargo = read_repo("Cargo.toml");
    let version = read_repo("VERSION");
    assert_eq!(version.trim(), package_version(&cargo));
    assert!(cargo.contains("name = \"cslw\""));
    assert!(
        cargo.contains("publish = true"),
        "cslw must be publishable to crates.io"
    );
    assert!(
        !cargo.contains("embed-languages"),
        "Uffda's product grammar feature must stay off"
    );
    let kith = cargo
        .lines()
        .find(|line| line.contains("kith-runtime"))
        .expect("kith-runtime dependency");
    assert!(
        kith.contains("version = \"0.1.3\""),
        "kith-runtime needs a crates.io version for publish: {kith}"
    );
    assert!(
        kith.contains("tag = \"0.1.3\""),
        "kith-runtime tag must stay 0.1.3: {kith}"
    );
    let uffda_pins = cargo
        .lines()
        .filter(|line| line.contains("uffda-runtime"))
        .count();
    assert_eq!(uffda_pins, 2, "{cargo}");
    for line in cargo.lines().filter(|line| line.contains("uffda-runtime")) {
        assert!(line.contains("version = \"0.11.2\""), "{line}");
        assert!(line.contains("tag = \"0.11.2\""), "{line}");
    }
    for needed in ["build.rs", "src/**/*.uff", "uffda.jsonc", "uffda.lock"] {
        assert!(cargo.contains(needed), "include must package {needed}");
    }

    let hooks = read_repo(".github/version.yml");
    let files: Vec<_> = hooks
        .lines()
        .filter_map(|line| line.trim().strip_prefix("file: "))
        .collect();
    assert_eq!(files, ["VERSION", "Cargo.toml"]);
    assert!(hooks.contains("(?<=^version = \").*(?=\")"));
    assert!(hooks.contains("flags: m"));
}

#[test]
// req:distribution-002
fn req_distribution_002_draft_release_attaches_cslw_assets() {
    let drafter = read_repo(".github/workflows/release-drafter.yml");
    assert!(drafter.contains("branches:\n      - main"));
    assert!(drafter.contains("[no ci]"));
    assert!(drafter.contains("semver set"));
    assert!(drafter.contains("cargo update -p cslw"));
    assert!(!drafter.contains("cargo update -p kith-runtime"));
    assert!(!drafter.contains("cargo update -p uffda-runtime"));
    assert!(drafter.contains("draft: true, prerelease: false"));
    assert!(drafter.contains("event_type='release-binaries'"));
    assert!(!drafter.contains("embed-languages"));

    let binaries = read_repo(".github/workflows/release-binaries.yml");
    assert!(binaries.contains("types: [release-binaries]"));
    assert!(binaries.contains("workflow_dispatch:"));
    assert!(binaries.contains("[0-9]+.[0-9]+.[0-9]+"));
    for target in [
        "x86_64-unknown-linux-gnu",
        "aarch64-unknown-linux-gnu",
        "x86_64-pc-windows-msvc",
        "aarch64-pc-windows-msvc",
        "x86_64-apple-darwin",
        "aarch64-apple-darwin",
    ] {
        assert!(binaries.contains(target), "{target}");
    }
    assert!(binaries.contains("cslw-${version}-${target}.exe"));
    assert!(binaries.contains("cslw-${version}-${target}"));
    assert!(binaries.contains("SHA256SUMS"));
    assert!(binaries.contains("install.sh"));
    assert!(binaries.contains("gh release upload"));
    assert!(binaries.contains("justinmchase/uffda/.github/actions/uffda-setup@0.11.2"));
    assert!(binaries.contains("version: 0.11.2"));
    assert!(binaries.contains("cargo build --locked --release --target"));
    assert!(binaries.contains("--bin cslw"));
    assert!(
        !binaries.contains("embed-languages"),
        "release build must not enable embed-languages"
    );
    assert!(
        !binaries.contains("--draft=false"),
        "attaching assets must not publish the draft"
    );

    let install = read_repo("scripts/install.sh");
    assert!(install.contains("cslw-${version}-${target}"));
    assert!(install.contains("SHA256SUMS"));
    assert!(install.contains("x86_64-unknown-linux-gnu"));
    assert!(install.contains("aarch64-unknown-linux-gnu"));
    assert!(install.contains("\"${PREFIX}/cslw\""));

    let action = read_repo(".github/actions/cslw-setup/action.yml");
    assert!(action.contains("SHA256SUMS"));
    assert!(action.contains("cslw-${version}-${target}"));
    assert!(action.contains("GITHUB_PATH"));
    for target in [
        "x86_64-unknown-linux-gnu",
        "aarch64-unknown-linux-gnu",
        "x86_64-pc-windows-msvc",
        "aarch64-pc-windows-msvc",
        "x86_64-apple-darwin",
        "aarch64-apple-darwin",
    ] {
        assert!(action.contains(target), "{target}");
    }
}

#[test]
// req:distribution-003
fn req_distribution_003_publish_is_crates_io_without_jsr() {
    let publish = read_repo(".github/workflows/publish.yml");
    assert!(publish.contains("types: [published]"));
    assert!(publish.contains("workflow_dispatch:"));
    assert!(publish.contains("environment: crates-io"));
    assert!(publish.contains("id-token: write"));
    assert!(publish.contains("cargo publish -p cslw --locked"));
    assert!(publish.contains("justinmchase/uffda/.github/actions/uffda-setup@0.11.2"));
    assert!(publish.contains("version: 0.11.2"));
    let commands = without_comments(&publish);
    assert!(!commands.contains("embed-languages"));
    assert!(
        !commands.to_ascii_lowercase().contains("jsr publish"),
        "Coleslaw has no JSR package"
    );
    assert!(!commands.contains("npx jsr"));
    assert!(
        !commands.contains("status=$?"),
        "do not copy Uffda's JSR retry, which treats a failed if as success"
    );
}
