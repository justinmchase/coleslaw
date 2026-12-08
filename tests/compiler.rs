use cslw::{
    check_source, embedded_declaration_urls, embedded_entry_url, parse_source, resolve_config,
    Input, OUTSIDE,
};
use serde_json::Value as Json;
use std::fs;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_cslw")
}

fn run(args: &[&str]) -> std::process::Output {
    Command::new(bin()).args(args).output().expect("run cslw")
}

fn stderr(output: &std::process::Output) -> String {
    String::from_utf8_lossy(&output.stderr).to_string()
}

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("cslw-{}-{}", std::process::id(), name));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

const SHELL: &str = r#"
export config ShellSettings {
  mode: ("job");
  jobName: (string);
}

export shape JobName = (string);

export mode BatchJob(jobName: (JobName)): Job {
  jobs {
    ExampleJob example;
  }
}

export program ShellDemo {
  config ShellSettings settings;
  arguments {
    0: settings.mode;
    1: settings.jobName;
  }
  mode settings.mode {
    "job" => BatchJob(settings.jobName);
  }
}
"#;

#[test]
// req:application-shell-001
fn req_application_shell_001_parses_shapes_and_keeps_start_state_spans() {
    let parsed = parse_source(SHELL, "shell.clsw").expect("parse shell");
    assert_eq!(parsed["kind"], "module");
    assert_eq!(parsed["source"], "shell.clsw");
    let shape = declaration(&parsed, "shape", "JobName");
    assert!(shape["span"]["start"]["offset"].as_u64().unwrap() > 0);
    let mode = declaration(&parsed, "mode", "BatchJob");
    assert_eq!(mode["parameters"][0]["name"], "jobName");
    assert!(
        mode["parameters"][0]["span"]["start"]["offset"]
            .as_u64()
            .unwrap()
            > 0
    );

    let source = "aggregate Counter {\n  identity id: (string) = \"\";\n  state Before {}\n  start state Ready {}\n  state After {}\n}\n";
    let aggregate = parse_source(source, "start-state.clsw").expect("parse start");
    let aggregate = declaration(&aggregate, "aggregate", "Counter");
    assert_eq!(aggregate["start"], "Ready");
    let names = aggregate["states"]
        .as_array()
        .unwrap()
        .iter()
        .map(|state| state["name"].as_str().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(names, ["Before", "Ready", "After"]);
    for state in aggregate["states"].as_array().unwrap() {
        let start = state["span"]["start"]["offset"].as_u64().unwrap() as usize;
        let end = state["span"]["end"]["offset"].as_u64().unwrap() as usize;
        let text = &source[start..end];
        let name = state["name"].as_str().unwrap();
        assert!(text.contains(name), "{text}");
        if name == "Ready" {
            assert!(text.contains("start"), "{text}");
        }
    }

    for invalid in [
        source.replace("start state Ready {}", "start Ready; state Ready {}"),
        source.replace("start state Ready {}", "state Ready {}"),
        source.replace("state After {}", "start state After {}"),
    ] {
        let error = parse_source(&invalid, "invalid-start.clsw").expect_err("refused start");
        assert!(error.to_string().contains("invalid-start.clsw"), "{error}");
    }

    let trailing = parse_source(&format!("{SHELL}\nnot-an-application"), "broken.clsw");
    let error = trailing.expect_err("trailing junk");
    assert!(error.to_string().contains("broken.clsw"), "{error}");
    assert!(error.to_string().contains("offset"), "{error}");

    let unsupported = parse_source("workflow Approval {}", "workflow.clsw");
    assert!(
        unsupported.is_err(),
        "unsupported declarations are not a clean parse"
    );
}

#[test]
// req:application-shell-002
fn req_application_shell_002_resolves_exports_and_reports_the_importer() {
    let dir = temp("imports");
    fs::write(
        dir.join("shared.clsw"),
        "export config Settings {\n  mode: (\"job\");\n}\n",
    )
    .unwrap();
    let importer = dir.join("app.clsw");
    fs::write(
        &importer,
        "import \"./shared.clsw\" Settings;\nexport program App {\n  config Settings settings;\n  mode settings.mode { \"job\" => Missing; }\n}\n",
    )
    .unwrap();
    let missing_mode = Command::new(bin())
        .arg("check")
        .arg(&importer)
        .output()
        .unwrap();
    assert!(!missing_mode.status.success());
    let error = stderr(&missing_mode);
    assert!(
        error.contains("unknown mode Missing") || error.contains("Missing"),
        "{error}"
    );

    fs::write(&importer, "import \"./shared.clsw\" Absent;\n").unwrap();
    let missing_export = run_in(&dir, &["check", "app.clsw"]);
    assert!(!missing_export.status.success());
    let error = stderr(&missing_export);
    assert!(error.contains("app.clsw"), "{error}");
    assert!(error.contains("Absent"), "{error}");
    assert!(error.contains("shared.clsw"), "{error}");

    fs::write(&importer, "import \"./missing.clsw\" Settings;\n").unwrap();
    let missing_file = run_in(&dir, &["check", "app.clsw"]);
    let error = stderr(&missing_file);
    assert!(error.contains("app.clsw"), "{error}");
    assert!(error.contains("missing.clsw"), "{error}");

    let collided = check_source(
        "export config Settings { mode: (\"job\"); }\nimport \"./shared.clsw\" Settings;\n",
        "collision.clsw",
    );
    let error = collided.expect_err("collision");
    assert!(error.to_string().contains("Settings"), "{error}");

    let unnamed = check_source("export Absent;\n", "export.clsw");
    let error = unnamed.expect_err("missing export");
    assert!(error.to_string().contains("Absent"), "{error}");
}

const SERVICE_IMPORT: &str =
    "import \"./example.cslw\" ExampleService ExampleContract ExampleMock;\n";

#[test]
// req:services-001
// req:application-shell-002
fn req_services_001_imports_a_service_as_separate_names() {
    let source = format!(
        "{SERVICE_IMPORT}\
export ExampleService;\n\
export ExampleContract;\n\
export ExampleMock;\n\
\n\
export mode Batch: Job {{\n\
  services {{\n\
    ExampleService example;\n\
  }}\n\
  jobs {{\n\
    ExampleJob exampleJob;\n\
  }}\n\
}}\n"
    );
    let module = parse_source(&source, "app.clsw").expect("ordinary import parses");
    let declarations = module["declarations"].as_array().expect("declarations");
    let service = declarations
        .iter()
        .find(|declaration| declaration["kind"] == "import")
        .expect("import");
    assert_eq!(service["moduleUrl"], "./example.cslw");
    let names = service["names"]
        .as_array()
        .expect("names")
        .iter()
        .filter_map(Json::as_str)
        .collect::<Vec<_>>();
    assert_eq!(names, ["ExampleService", "ExampleContract", "ExampleMock"]);
    let kinds: Vec<_> = declarations
        .iter()
        .filter_map(|declaration| declaration["kind"].as_str())
        .collect();
    assert!(
        !kinds
            .iter()
            .any(|kind| { matches!(*kind, "serviceImport" | "contract" | "component" | "mock") }),
        "{kinds:?}"
    );

    let dir = temp("service-import");
    assert!(!dir.join("example.cslw").exists());
    let app = dir.join("app.clsw");
    fs::write(&app, &source).unwrap();
    let checked = run(&["check", app.to_str().unwrap()]);
    assert!(checked.status.success(), "{}", stderr(&checked));
    assert_eq!(String::from_utf8_lossy(&checked.stdout), "ok\n");
    assert!(
        !stderr(&checked).contains("without a Mock"),
        "{}",
        stderr(&checked)
    );

    let ran = run(&["run", app.to_str().unwrap()]);
    assert!(!ran.status.success());
    assert!(stderr(&ran).contains(OUTSIDE), "{}", stderr(&ran));

    let collided = check_source(
        "import \"./example.cslw\" ExampleService;\nimport \"./other.cslw\" ExampleService;\n",
        "collision.clsw",
    );
    let error = collided.expect_err("duplicate service name");
    assert!(error.to_string().contains("ExampleService"), "{error}");

    for (name, source) in [
        (
            "keyword.clsw",
            "import service \"./example.cslw\" ExampleService;\n",
        ),
        ("contract.clsw", "contract Pay {}\n"),
        ("component.clsw", "component Pay {}\n"),
        ("mock.clsw", "mock Pay {}\n"),
        (
            "service-body.clsw",
            "service Pay { query Get (string) -> (string); }\n",
        ),
    ] {
        let error = parse_source(source, name).expect_err("authoring refused");
        assert!(error.to_string().contains(name), "{error}");
    }
}

#[test]
// req:services-002
fn req_services_002_warns_when_a_service_export_omits_its_mock() {
    let dir = temp("service-warning");
    let app = dir.join("app.clsw");

    let import_only = "import \"./example.cslw\" ExampleService ExampleContract;\n";
    fs::write(&app, import_only).unwrap();
    let imported = run(&["check", app.to_str().unwrap()]);
    assert!(imported.status.success(), "{}", stderr(&imported));
    assert_eq!(String::from_utf8_lossy(&imported.stdout), "ok\n");
    assert!(
        !stderr(&imported).contains("without a Mock"),
        "an import does not warn: {}",
        stderr(&imported)
    );

    fs::write(
        &app,
        "\
import \"./example.cslw\" ExampleService ExampleContract ExampleMock;
export ExampleService;
export ExampleContract;
",
    )
    .unwrap();
    let checked = run(&["check", app.to_str().unwrap()]);
    assert!(checked.status.success(), "{}", stderr(&checked));
    assert_eq!(String::from_utf8_lossy(&checked.stdout), "ok\n");
    let warning = stderr(&checked);
    assert!(warning.contains("warning:"), "{warning}");
    assert!(warning.contains("ExampleService"), "{warning}");
    assert!(warning.contains("export names"), "{warning}");
    assert!(warning.contains("without a Mock"), "{warning}");

    let compiled = run(&["compile", app.to_str().unwrap()]);
    assert!(compiled.status.success(), "{}", stderr(&compiled));
    assert!(
        stderr(&compiled).contains("without a Mock"),
        "{}",
        stderr(&compiled)
    );

    fs::write(
        &app,
        "\
import \"./example.cslw\" ExampleService ExampleContract ExampleMock;
export ExampleService;
export ExampleContract;
export ExampleMock;
",
    )
    .unwrap();
    let quiet = run(&["check", app.to_str().unwrap()]);
    assert!(quiet.status.success(), "{}", stderr(&quiet));
    assert!(
        !stderr(&quiet).contains("without a Mock"),
        "{}",
        stderr(&quiet)
    );
}

#[test]
// req:services-003
fn req_services_003_app_only_imports_the_native_service() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let app = root.join("examples/service/app.clsw");
    let native = root.join("examples/service/native.rs");
    let source = fs::read_to_string(&app).unwrap();
    assert!(
        source.contains("import \"./example.cslw\" ExampleService ExampleContract ExampleMock;")
    );
    let module = parse_source(&source, "app.clsw").expect("app parses");
    let kinds: Vec<_> = module["declarations"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|declaration| declaration["kind"].as_str())
        .collect();
    assert!(
        !kinds
            .iter()
            .any(|kind| { matches!(*kind, "contract" | "component" | "mock" | "serviceImport") }),
        "{kinds:?}"
    );
    let native_source = fs::read_to_string(&native).unwrap();
    assert!(native_source.contains("fn embed"));
    assert!(native_source.contains("ExampleService"));
    assert!(native_source.contains("ExampleContract"));
    assert!(native_source.contains("ExampleMock"));
    assert!(!app.with_file_name("example.cslw").exists());

    let checked = run(&["check", app.to_str().unwrap()]);
    assert!(checked.status.success(), "{}", stderr(&checked));
    assert_eq!(String::from_utf8_lossy(&checked.stdout), "ok\n");
    assert!(
        !stderr(&checked).contains("without a Mock"),
        "{}",
        stderr(&checked)
    );
}

#[test]
// req:services-004
fn req_services_004_wires_the_imported_contract() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let ping = root.join("examples/service/ping.clsw");
    let app = root.join("examples/service/app.clsw");

    let checked = run(&["check", ping.to_str().unwrap()]);
    assert!(checked.status.success(), "{}", stderr(&checked));
    assert_eq!(String::from_utf8_lossy(&checked.stdout), "ok\n");
    assert!(
        !stderr(&checked).contains("without a Mock"),
        "{}",
        stderr(&checked)
    );

    let source = fs::read_to_string(&ping).unwrap();
    let parsed = parse_source(&source, "ping.clsw").expect("parse ping");
    let mode_decl = declaration(&parsed, "mode", "JobMode");
    assert!(mode_decl["modeKind"].is_null(), "{mode_decl}");
    assert!(
        mode_decl["attributes"].as_array().unwrap().is_empty(),
        "{mode_decl}"
    );
    let jobs = mode_decl["sections"]
        .as_array()
        .unwrap()
        .iter()
        .find(|section| section["name"] == "jobs")
        .expect("jobs");
    let job_decl = declaration(&parsed, "job", "Ping");
    assert!(job_decl["attributes"].as_array().unwrap().is_empty());
    let services = mode_decl["sections"]
        .as_array()
        .unwrap()
        .iter()
        .find(|section| section["name"] == "services")
        .expect("services");
    assert_eq!(services["bindings"][0]["name"], "example");
    assert_eq!(
        services["bindings"][0]["component"]["segments"][0],
        "ExampleService"
    );
    assert!(services["bindings"][0]["arguments"]
        .as_array()
        .unwrap()
        .is_empty());
    assert_eq!(jobs["bindings"][0]["name"], "ping");
    assert_eq!(jobs["bindings"][0]["component"]["segments"][0], "Ping");
    let application = declaration(&parsed, "application", "PingApplication");
    assert_eq!(application["modes"][0]["label"], "job");
    assert_eq!(application["modes"][0]["mode"]["segments"][0], "JobMode");
    assert!(application["modes"][0].get("arguments").is_none());
    let program = interpreted(&source, "ping.clsw");
    assert!(
        program["contracts"]
            .as_array()
            .unwrap()
            .iter()
            .any(|contract| contract["name"] == "ExampleContract"),
        "{program}"
    );
    let service = program["components"]
        .as_array()
        .unwrap()
        .iter()
        .find(|component| component["name"] == "ExampleService")
        .expect("fulfilling component");
    assert_eq!(service["fulfills"][0], "ExampleContract");
    assert!(
        program["components"]
            .as_array()
            .unwrap()
            .iter()
            .any(|component| component["name"] == "ExampleMock"),
        "the mock is embedded"
    );
    let scene = &program["scenes"][0]["root"];
    assert_eq!(scene["component"], "PingApplication");
    let mode = child(scene, "job");
    assert_eq!(mode["component"], "JobMode");
    let job = child(mode, "ping");
    assert_eq!(job["component"], "Ping");
    let example = child(job, "example");
    assert_eq!(example["component"], "ExampleService");
    let port = program["components"]
        .as_array()
        .unwrap()
        .iter()
        .find(|component| component["name"] == "Ping")
        .unwrap()["ports"]
        .as_array()
        .unwrap()
        .iter()
        .find(|port| port["name"] == "example")
        .expect("example port");
    assert_eq!(port["component"], "ExampleContract");
    let scene_text = serde_json::to_string(&program["scenes"]).unwrap();
    assert!(
        !scene_text.contains("ExampleMock"),
        "run does not construct the mock: {scene_text}"
    );

    let ran = run(&["run", ping.to_str().unwrap(), "job", "ping"]);
    assert!(ran.status.success(), "{}", stderr(&ran));
    assert_eq!(ran.status.code(), Some(0));

    let untouched = run(&["run", app.to_str().unwrap()]);
    assert!(!untouched.status.success());
    assert!(
        stderr(&untouched).contains(OUTSIDE),
        "{}",
        stderr(&untouched)
    );
}

#[test]
// req:application-shell-003
fn req_application_shell_003_matches_reached_settings_and_hides_secrets() {
    let source = r#"
export config Settings {
  mode: ("api" | "job");
  name: (string);
  secret token: (string);
  nested { port: (string); }
}
export mode Api: Web { controllers { Host http; } }
export mode Batch(name: (string)): Job { jobs { Host example; } }
export program App {
  config Settings settings;
  arguments { 0: settings.mode; }
  mode settings.mode {
    "api" => Api;
    "job" => Batch(settings.name);
  }
}
"#;
    let module = parse_source(source, "config.clsw").unwrap();
    let resolved = resolve_config(
        &module,
        &Input {
            arguments: vec!["job".into(), "--mode".into(), "api".into()],
            environment: vec![("MODE".into(), "job".into())],
        },
    )
    .unwrap();
    assert_eq!(resolved.label, "api");
    assert_eq!(resolved.settings["mode"], "api");
    assert!(resolved.settings.get("token").is_none());

    let from_env = resolve_config(
        &module,
        &Input {
            arguments: vec![],
            environment: vec![("MODE".into(), "api".into())],
        },
    )
    .unwrap();
    assert_eq!(from_env.label, "api");

    let positional = resolve_config(
        &module,
        &Input {
            arguments: vec!["job".into(), "--name".into(), "migrate".into()],
            environment: vec![],
        },
    )
    .unwrap();
    assert_eq!(positional.label, "job");
    assert_eq!(positional.job.as_deref(), Some("example"));

    let secret = resolve_config(
        &module,
        &Input {
            arguments: vec![
                "--mode".into(),
                "job".into(),
                "--token".into(),
                "s3cret".into(),
                "--name".into(),
                "migrate".into(),
            ],
            environment: vec![],
        },
    );
    let secret = secret.expect("an unreached secret is not required and is not resolved");
    assert!(
        !format!("{secret:?}").contains("s3cret"),
        "unreached secret leaked into {secret:?}"
    );
    let bad_secret = resolve_config(
        &module,
        &Input {
            arguments: vec![
                "--mode".into(),
                "api".into(),
                "--token".into(),
                "s3cret-value".into(),
            ],
            environment: vec![],
        },
    );
    // api does not reach token, so the secret is not required and its value is not diagnosed.
    assert!(bad_secret.is_ok(), "{}", bad_secret.err().unwrap());

    let leaked = resolve_config(
        &module,
        &Input {
            arguments: vec!["--mode".into(), "nope".into()],
            environment: vec![],
        },
    )
    .expect_err("invalid mode");
    assert!(!leaked.to_string().contains("nope"), "{leaked}");
    assert!(leaked.to_string().contains("mode"), "{leaked}");
}

#[test]
// req:application-shell-004
fn req_application_shell_004_selects_one_mode_and_one_job() {
    let source = r#"
export config Settings {
  mode: (string);
  jobName: (string);
}
export mode Batch(jobName: (string)): Job {
  jobs { First first; Second second; }
}
export program App {
  config Settings settings;
  mode settings.mode {
    "job" => Batch(settings.jobName);
    "job" => Batch(settings.jobName);
  }
}
"#;
    let error = check_source(source, "dup.clsw").expect_err("duplicate label");
    assert!(error.to_string().contains("job"), "{error}");

    let source = source.replace(
        "\"job\" => Batch(settings.jobName);\n    \"job\"",
        "\"other\" => Batch(settings.jobName);\n    \"job\"",
    );
    let module = parse_source(&source, "jobs.clsw").unwrap();
    let unknown = resolve_config(
        &module,
        &Input {
            arguments: vec![
                "--mode".into(),
                "missing".into(),
                "--job-name".into(),
                "first".into(),
            ],
            environment: vec![],
        },
    )
    .expect_err("unknown label");
    assert!(unknown.to_string().contains("job"), "{unknown}");
    assert!(unknown.to_string().contains("other"), "{unknown}");

    let selected = resolve_config(
        &module,
        &Input {
            arguments: vec![
                "--mode".into(),
                "job".into(),
                "--job-name".into(),
                "first".into(),
            ],
            environment: vec![],
        },
    )
    .unwrap();
    assert_eq!(selected.job.as_deref(), Some("first"));

    let unknown_job = resolve_config(
        &module,
        &Input {
            arguments: vec![
                "--mode".into(),
                "job".into(),
                "--job-name".into(),
                "third".into(),
            ],
            environment: vec![],
        },
    )
    .expect_err("unknown job");
    assert!(unknown_job.to_string().contains("first"), "{unknown_job}");
    assert!(unknown_job.to_string().contains("second"), "{unknown_job}");

    let mismatch = check_source(
        r#"
export config Settings { mode: ("job"); }
export mode Batch(name: (string)): Job { jobs { Only only; } }
export program App {
  config Settings settings;
  mode settings.mode { "job" => Batch; }
}
"#,
        "arity.clsw",
    )
    .expect_err("argument count");
    assert!(mismatch.to_string().contains("arguments"), "{mismatch}");
}

#[test]
// req:application-shell-005
fn req_application_shell_005_rejects_illegal_composition() {
    let wrong_section = check_source(
        r#"
export config Settings { mode: ("api"); }
export mode Api: Web { jobs { Host example; } }
export program App {
  config Settings settings;
  mode settings.mode { "api" => Api; }
}
"#,
        "section.clsw",
    )
    .expect_err("jobs in web");
    assert!(
        wrong_section.to_string().contains("cannot declare jobs"),
        "{wrong_section}"
    );

    let cycle = check_source(
        r#"
export config Settings { mode: ("api"); }
export mode Api: Web {
  services { A(b) a; B(a) b; }
  controllers { Host http; }
}
export program App {
  config Settings settings;
  mode settings.mode { "api" => Api; }
}
"#,
        "cycle.clsw",
    )
    .expect_err("cycle");
    assert!(cycle.to_string().contains("cycle"), "{cycle}");

    let aggregate = check_source(
        r#"
export context Shop { counter: Counter; }
aggregate Counter {
  identity id: (string) = "";
  start state Ready {}
}
export config Settings { mode: ("api"); }
export mode Api: Web {
  managers { Counter counter; }
  controllers { Host http; }
}
export program App {
  config Settings settings;
  mode settings.mode { "api" => Api; }
}
"#,
        "storage.clsw",
    )
    .expect_err("direct aggregate");
    assert!(aggregate.to_string().contains("aggregate"), "{aggregate}");
}

#[test]
// req:application-shell-007 req:compiler-001
fn req_application_shell_007_separates_parse_check_and_lowering() {
    let dir = temp("cli");
    let path = dir.join("app.clsw");
    fs::write(&path, SHELL).unwrap();
    let path = path.to_str().unwrap();

    let version = run(&["--version"]);
    assert!(version.status.success(), "{}", stderr(&version));
    assert_eq!(
        String::from_utf8_lossy(&version.stdout).trim(),
        env!("CARGO_PKG_VERSION")
    );

    let parsed = run(&["parse", path]);
    assert!(parsed.status.success(), "{}", stderr(&parsed));
    let tree: Json = serde_json::from_slice(&parsed.stdout).expect("syntax tree");
    assert_eq!(tree["kind"], "module");
    assert!(tree.get("declarations").is_some());

    let checked = run(&["check", path]);
    assert!(checked.status.success(), "{}", stderr(&checked));
    assert_eq!(String::from_utf8_lossy(&checked.stdout), "ok\n");

    let compiled = run(&["compile", path]);
    assert!(compiled.status.success(), "{}", stderr(&compiled));
    let artifact = dir.join("app.clsw.ast");
    assert!(artifact.is_file(), "compile writes a Coleslaw AST artifact");
    let document: Json = serde_json::from_str(&fs::read_to_string(&artifact).unwrap()).unwrap();
    assert_eq!(document["version"], env!("CARGO_PKG_VERSION"));
    assert!(document.get("module").is_some());
    assert!(document.get("program").is_none());

    let ran = run(&["run", path]);
    assert!(!ran.status.success());
    assert!(stderr(&ran).contains(OUTSIDE), "{}", stderr(&ran));

    let fmt = run(&["fmt", path]);
    assert!(!fmt.status.success());
    let fmt_error = stderr(&fmt);
    assert!(fmt_error.contains("fmt"), "{fmt_error}");
    assert!(!fmt_error.contains("implemented"), "{fmt_error}");

    let unknown = run(&["nope"]);
    assert!(!unknown.status.success());

    let stale = dir.join("stale.clsw.ast");
    fs::write(&stale, r#"{"version":"9.9.9"}"#).unwrap();
    let incompatible = run(&["run", stale.to_str().unwrap()]);
    assert!(
        stderr(&incompatible).contains("incompatible artifact version"),
        "{}",
        stderr(&incompatible)
    );
    fs::write(
        &artifact,
        format!(
            r#"{{"version":"{}","dependencies":[{{"specifier":"./missing.clsw","present":false}}]}}"#,
            env!("CARGO_PKG_VERSION")
        ),
    )
    .unwrap();
    let stale = run(&["run", artifact.to_str().unwrap()]);
    assert!(
        stderr(&stale).contains("stale dependency ./missing.clsw"),
        "{}",
        stderr(&stale)
    );
}

#[test]
// req:application-shell-008
fn req_application_shell_008_rejects_typescript_hosts_without_starting_them() {
    let typescript =
        check_source("import \"./host.ts\" ExampleJob;\n", "host.clsw").expect_err("typescript");
    assert!(
        typescript.to_string().contains("TypeScript"),
        "{typescript}"
    );

    let custom = check_source(
        r#"
export config Settings { mode: ("job"); }
export mode Batch: Custom { jobs { ExampleJob example; } }
export program App {
  config Settings settings;
  mode settings.mode { "job" => Batch; }
}
"#,
        "custom.clsw",
    )
    .expect_err("custom kind");
    assert!(custom.to_string().contains("Custom"), "{custom}");

    let shadowed = check_source(
        "import \"./kinds.clsw\" Web;\nexport mode Api: Web { controllers { Host http; } }\n",
        "shadow.clsw",
    )
    .expect_err("shadow");
    assert!(
        shadowed.to_string().contains("shadowed") || shadowed.to_string().contains("Web"),
        "{shadowed}"
    );

    check_source(SHELL, "shell.clsw").expect("check does not start the host job");
}

#[test]
// req:application-shell-011 req:compiler-002
fn req_application_shell_011_checks_context_ports_and_sends() {
    let counter = include_str!("../examples/domain/counter-runtime.clsw");
    check_source(counter, "counter-runtime.clsw").expect("counter checks");

    let swapped = counter.replace(
        "counter: Counter;\n  manager: CounterManager(counter);",
        "manager: CounterManager(counter);\n  counter: Counter;",
    );
    check_source(&swapped, "order.clsw").expect("bindings resolve independent of order");

    let wrong_count = check_source(
        &counter.replace("CounterManager(counter)", "CounterManager"),
        "arity.clsw",
    )
    .expect_err("argument count");
    assert!(
        wrong_count.to_string().contains("dependencies"),
        "{wrong_count}"
    );

    let imported = {
        let dir = temp("context-import");
        fs::write(
            dir.join("shared.clsw"),
            "export aggregate Counter {\n  identity id: (string) = \"\";\n  start state Ready {}\n}\n",
        )
        .unwrap();
        fs::write(
            dir.join("app.clsw"),
            "import \"./shared.clsw\" Counter;\nexport context Shop { counter: Counter; }\n",
        )
        .unwrap();
        run_in(&dir, &["check", "app.clsw"])
    };
    assert!(!imported.status.success());
    assert!(
        stderr(&imported).contains("imported"),
        "{}",
        stderr(&imported)
    );

    let by_type = check_source(
        r#"
export context Shop {
  counter: Counter;
  manager: CounterManager(counter);
}
aggregate Counter {
  identity id: (string) = "";
  command Increment: (string);
  start state Ready {}
}
manager CounterManager(counter: Counter) {
  operation Increment {
    input: (string);
    result: (string);
    send Counter.Increment { identity: input; payload: input; }
  }
}
"#,
        "filter.clsw",
    )
    .expect_err("component filter");
    assert!(by_type.to_string().contains("port"), "{by_type}");

    let field = check_source(
        r#"
export context Shop { counter: Counter; }
aggregate Counter {
  identity id: (string) = "";
  field count: (number) = 0;
  field count: (number) = 1;
  event Incremented: (number);
  start state Ready {
    event Incremented { set missing = input; }
  }
}
"#,
        "fields.clsw",
    )
    .expect_err("fields");
    let message = field.to_string();
    assert!(message.contains("duplicate"), "{message}");
    assert!(message.contains("missing"), "{message}");
}

#[test]
// req:compiler-003 req:application-shell-009 req:application-shell-010
fn req_compiler_003_runs_the_counter_scene() {
    let source = include_str!("../examples/domain/counter-runtime.clsw");
    let dir = temp("counter-scene");
    let path = dir.join("counter-runtime.clsw");
    fs::write(&path, source).unwrap();

    let checked = run_in(&dir, &["check", "counter-runtime.clsw"]);
    assert!(checked.status.success(), "{}", stderr(&checked));
    assert_eq!(String::from_utf8_lossy(&checked.stdout), "ok\n");

    let compiled = run_in(&dir, &["compile", "counter-runtime.clsw"]);
    assert!(compiled.status.success(), "{}", stderr(&compiled));
    let artifact = dir.join("counter-runtime.clsw.ast");
    assert!(artifact.is_file(), "compile writes the artifact");
    let document: Json = serde_json::from_str(&fs::read_to_string(&artifact).unwrap()).unwrap();
    assert_eq!(document["version"], env!("CARGO_PKG_VERSION"));
    assert!(document.get("module").is_some());
    assert!(
        document.get("program").is_none(),
        "compile must not embed a Kith program"
    );
    let module = serde_json::to_string(&document["module"]).unwrap();
    assert!(module.contains("program"), "{module}");
    assert!(module.contains("Counter"), "{module}");

    let server = Server::start(&dir, &["run", "counter-runtime.clsw"]);
    let first = server.request(
        "POST",
        "/counters/abc",
        Some("application/json"),
        Some(br#"{"by":2}"#),
    );
    assert_eq!(first.status, 200, "{first:?}");
    assert_eq!(first.header("content-type"), Some("application/json"));
    assert_eq!(first.json["kind"], "accepted");
    assert_eq!(first.json["version"], 1);
    assert_eq!(first.json["events"][0]["payload"]["count"], 2);
    assert_eq!(first.json["events"][0]["payload"]["id"], "abc");
    assert_eq!(first.json["events"][0]["name"], "Incremented");

    let second = server.request(
        "POST",
        "/counters/abc",
        Some("application/json"),
        Some(br#"{"by":3}"#),
    );
    assert_eq!(second.status, 200, "{second:?}");
    assert_eq!(second.json["version"], 2);
    assert_eq!(second.json["events"][0]["payload"]["count"], 5);

    let method = server.request("GET", "/counters/abc", None, None);
    assert_eq!(method.status, 405, "{method:?}");
    assert_eq!(method.header("allow"), Some("POST"));
    assert_eq!(
        method.header("content-type"),
        Some("application/problem+json")
    );

    let missing = server.request(
        "POST",
        "/nope",
        Some("application/json"),
        Some(br#"{"by":1}"#),
    );
    assert_eq!(missing.status, 404, "{missing:?}");

    let query = server.request(
        "POST",
        "/counters/abc?x=1",
        Some("application/json"),
        Some(br#"{"by":1}"#),
    );
    assert_eq!(query.status, 400, "{query:?}");

    let broken = server.request(
        "POST",
        "/counters/abc",
        Some("application/json"),
        Some(b"{"),
    );
    assert_eq!(broken.status, 400, "{broken:?}");

    let extra = server.request(
        "POST",
        "/counters/abc",
        Some("application/json"),
        Some(br#"{"by":1,"extra":true}"#),
    );
    assert_eq!(extra.status, 400, "{extra:?}");

    let text = server.request(
        "POST",
        "/counters/abc",
        Some("text/plain"),
        Some(b"{\"by\":1}"),
    );
    assert_eq!(text.status, 415, "{text:?}");

    let port = server.port;
    drop(server);
    let closed = TcpStream::connect(("127.0.0.1", port));
    assert!(
        closed.is_err(),
        "the listener is closed after the process stops"
    );

    let artifact_server = Server::start(&dir, &["run", "counter-runtime.clsw.ast"]);
    let from_artifact = artifact_server.request(
        "POST",
        "/counters/from-artifact",
        Some("application/json"),
        Some(br#"{"by":4}"#),
    );
    assert_eq!(from_artifact.status, 200, "{from_artifact:?}");
    assert_eq!(from_artifact.json["events"][0]["payload"]["count"], 4);
    drop(artifact_server);

    let rejected = Command::new(bin())
        .current_dir(&dir)
        .args(["run", "counter-runtime.clsw"])
        .env("MODE", "nope")
        .env("PORT", "9")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn");
    // Grammar compile is per process. Eight seconds is not enough when CI is
    // running the rest of the suite, so the kill landed before any diagnostic.
    let rejected = finish_child(rejected, Duration::from_secs(30));
    let rejected_out = format!(
        "{}{}",
        String::from_utf8_lossy(&rejected.stdout),
        stderr(&rejected)
    );
    assert!(!rejected.status.success(), "{rejected_out}");
    assert!(
        rejected_out.contains("No mode matches") || rejected_out.contains("does not match"),
        "{rejected_out}"
    );
    assert!(!rejected_out.contains("Server running"), "{rejected_out}");
}

#[test]
// req:compiler-004
fn req_compiler_004_runs_the_hello_scene() {
    let source = include_str!("../examples/hello/hello.clsw");
    let dir = temp("hello-scene");
    let path = dir.join("hello.clsw");
    fs::write(&path, source).unwrap();

    let checked = run_in(&dir, &["check", "hello.clsw"]);
    assert!(checked.status.success(), "{}", stderr(&checked));
    assert_eq!(String::from_utf8_lossy(&checked.stdout), "ok\n");

    let compiled = run_in(&dir, &["compile", "hello.clsw"]);
    assert!(compiled.status.success(), "{}", stderr(&compiled));
    let artifact = dir.join("hello.clsw.ast");
    assert!(artifact.is_file(), "compile writes the artifact");
    let document: Json = serde_json::from_str(&fs::read_to_string(&artifact).unwrap()).unwrap();
    assert_eq!(document["version"], env!("CARGO_PKG_VERSION"));
    assert!(document.get("module").is_some());
    assert!(
        document.get("program").is_none(),
        "compile must not embed a Kith program"
    );
    let module = serde_json::to_string(&document["module"]).unwrap();
    assert!(module.contains("HelloApplication"), "{module}");
    assert!(module.contains("Stdio"), "{module}");
    assert!(
        !module.contains("kith:stdio"),
        "Coleslaw source must not import kith:stdio: {module}"
    );

    let default = run_in(&dir, &["run", "hello.clsw", "job", "hello"]);
    assert!(default.status.success(), "{}", stderr(&default));
    assert_eq!(String::from_utf8_lossy(&default.stdout), "Hello World!\n");

    let from_artifact = run_in(
        &dir,
        &["run", "hello.clsw.ast", "job", "hello", "--name", "Ada"],
    );
    assert!(from_artifact.status.success(), "{}", stderr(&from_artifact));
    assert_eq!(
        String::from_utf8_lossy(&from_artifact.stdout),
        "Hello Ada!\n"
    );

    let named = run_in(
        &dir,
        &["run", "hello.clsw", "job", "hello", "--name", "Justin"],
    );
    assert!(named.status.success(), "{}", stderr(&named));
    assert_eq!(String::from_utf8_lossy(&named.stdout), "Hello Justin!\n");

    let short = run_in(
        &dir,
        &[
            "run",
            "hello.clsw",
            "job",
            "hello",
            "-n",
            "Justin",
            "-p",
            "Question",
        ],
    );
    assert!(short.status.success(), "{}", stderr(&short));
    assert_eq!(String::from_utf8_lossy(&short.stdout), "Hello Justin?\n");

    let both = run_in(
        &dir,
        &[
            "run",
            "hello.clsw",
            "job",
            "hello",
            "-p",
            "exclamationquestion",
        ],
    );
    assert!(both.status.success(), "{}", stderr(&both));
    assert_eq!(String::from_utf8_lossy(&both.stdout), "Hello World!?\n");

    let bad_mode = run_in(&dir, &["run", "hello.clsw", "web", "hello"]);
    assert!(!bad_mode.status.success(), "{}", stderr(&bad_mode));
    let bad_out = format!(
        "{}{}",
        String::from_utf8_lossy(&bad_mode.stdout),
        stderr(&bad_mode)
    );
    assert!(bad_out.contains("unknown mode"), "{bad_out}");
    assert!(!bad_out.contains("Hello "), "{bad_out}");

    let bad_job = run_in(&dir, &["run", "hello.clsw", "job", "nope"]);
    assert!(!bad_job.status.success(), "{}", stderr(&bad_job));
    let bad_job_out = format!(
        "{}{}",
        String::from_utf8_lossy(&bad_job.stdout),
        stderr(&bad_job)
    );
    assert!(bad_job_out.contains("unknown job"), "{bad_job_out}");
}

const WRITE_JOB: &str = r#"
job WriteJob {
  start state Note {
    send to stdio @Write "hi";
  }
}

export mode JobMode {
  services {
    stdio = Stdio();
  }
  jobs {
    write = WriteJob(stdio);
  }
}

export application WriteApplication {
  modes {
    job = JobMode;
  }
}
"#;

#[test]
// req:compiler-007
fn req_compiler_007_lowers_application_job_and_domain_forms() {
    let hello = include_str!("../examples/hello/hello.clsw");
    let program = interpreted(hello, "hello.clsw");
    let root = &program["scenes"][0]["root"];
    assert_eq!(root["component"], "HelloApplication");
    let mode = child(root, "JobMode");
    assert_eq!(mode["component"], "JobMode");
    let job = child(mode, "hello");
    assert_eq!(job["component"], "Hello");
    assert_eq!(child(job, "stdio")["component"], "Stdio");
    let hello_job = serde_json::to_string(
        program["components"]
            .as_array()
            .unwrap()
            .iter()
            .find(|component| component["name"] == "Hello")
            .unwrap(),
    )
    .unwrap();
    assert!(hello_job.contains("Log"), "{hello_job}");
    assert!(program["components"]
        .as_array()
        .unwrap()
        .iter()
        .any(|component| component["name"] == "HelloApplication"));

    let write_parsed = parse_source(WRITE_JOB, "write.clsw").expect("parse write");
    let write_mode = declaration(&write_parsed, "mode", "JobMode");
    assert!(write_mode["modeKind"].is_null(), "{write_mode}");
    assert!(write_mode["attributes"].as_array().unwrap().is_empty());
    let write_services = write_mode["sections"]
        .as_array()
        .unwrap()
        .iter()
        .find(|section| section["name"] == "services")
        .expect("services");
    assert_eq!(write_services["bindings"][0]["name"], "stdio");
    assert_eq!(
        write_services["bindings"][0]["component"]["segments"][0],
        "Stdio"
    );
    let write_jobs = write_mode["sections"]
        .as_array()
        .unwrap()
        .iter()
        .find(|section| section["name"] == "jobs")
        .expect("jobs");
    assert_eq!(write_jobs["bindings"][0]["name"], "write");
    assert_eq!(
        write_jobs["bindings"][0]["component"]["segments"][0],
        "WriteJob"
    );
    let write_app = declaration(&write_parsed, "application", "WriteApplication");
    assert_eq!(write_app["modes"][0]["label"], "job");
    assert_eq!(write_app["modes"][0]["mode"]["segments"][0], "JobMode");
    assert!(write_app["modes"][0].get("arguments").is_none());
    let write = interpreted(WRITE_JOB, "write.clsw");
    let write_root = &write["scenes"][0]["root"];
    assert_eq!(write_root["component"], "WriteApplication");
    let write_mode_node = child(write_root, "job");
    assert_eq!(write_mode_node["component"], "JobMode");
    let write_job_node = child(write_mode_node, "write");
    assert_eq!(write_job_node["component"], "WriteJob");
    assert_eq!(child(write_job_node, "stdio")["component"], "Stdio");
    let write_job = serde_json::to_string(
        write["components"]
            .as_array()
            .unwrap()
            .iter()
            .find(|component| component["name"] == "WriteJob")
            .unwrap(),
    )
    .unwrap();
    assert!(write_job.contains("Write"), "{write_job}");
    assert!(
        !write_job.contains("Log"),
        "the interpreter must pass @Write through: {write_job}"
    );
    let dir = temp("write-job");
    let path = dir.join("write.clsw");
    fs::write(&path, WRITE_JOB).unwrap();
    let ran = run_in(&dir, &["run", "write.clsw", "job", "write"]);
    assert!(ran.status.success(), "{}", stderr(&ran));
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "hi");

    let greeted = run_in(
        &PathBuf::from(env!("CARGO_MANIFEST_DIR")),
        &["run", "examples/hello/hello.clsw", "job", "hello"],
    );
    assert!(greeted.status.success(), "{}", stderr(&greeted));
    assert_eq!(String::from_utf8_lossy(&greeted.stdout), "Hello World!\n");

    let counter = include_str!("../examples/domain/counter-runtime.clsw");
    let counter_program = interpreted(counter, "counter-runtime.clsw");
    for name in [
        "Application",
        "CounterApi",
        "CounterHttp",
        "CounterManager",
        "Counter",
    ] {
        assert!(
            counter_program["components"]
                .as_array()
                .unwrap()
                .iter()
                .any(|component| component["name"] == name),
            "missing {name}"
        );
    }
    let counter_root = &counter_program["scenes"][0]["root"];
    assert_eq!(counter_root["component"], "Application");
    let mode = child(counter_root, "CounterApi");
    assert_eq!(mode["component"], "CounterApi");
    let http = child(mode, "http");
    assert_eq!(http["component"], "CounterHttp");
    let manager = child(http, "manager");
    assert_eq!(manager["component"], "CounterManager");
    let aggregate = child(manager, "counter");
    assert_eq!(aggregate["component"], "Counter");
}

fn interpreted(source: &str, name: &str) -> Json {
    let module = parse_source(source, name).unwrap_or_else(|error| panic!("{name}: {error}"));
    let prepared =
        cslw::interpret::interpret(&module).unwrap_or_else(|error| panic!("{name}: {error}"));
    serde_json::to_value(&prepared.program).unwrap()
}

fn child<'a>(node: &'a Json, key: &str) -> &'a Json {
    node["children"]
        .as_array()
        .unwrap()
        .iter()
        .find(|child| child["key"] == key)
        .unwrap_or_else(|| panic!("missing child {key} in {node}"))
}

#[test]
// req:compiler-005
fn req_compiler_005_embeds_resolved_grammar_closure() {
    let entry = embedded_entry_url();
    assert!(
        entry.contains("application.uff"),
        "entry should be the Coleslaw language module: {entry}"
    );
    let urls: Vec<_> = embedded_declaration_urls().collect();
    assert!(
        urls.len() > 2,
        "resolved closure should include dependency modules, got {}",
        urls.len()
    );
    assert!(
        urls.iter().any(|url| url.contains("application.uff")),
        "{urls:?}"
    );
    assert!(
        urls.iter()
            .any(|url| url.starts_with("jsr:") || url.starts_with("https://")),
        "closure should include dependency module URLs: {urls:?}"
    );

    let dir = temp("embedded-grammar");
    fs::write(
        dir.join("hello.clsw"),
        include_str!("../examples/hello/hello.clsw"),
    )
    .unwrap();
    let parsed = run_in(&dir, &["parse", "hello.clsw"]);
    assert!(parsed.status.success(), "{}", stderr(&parsed));
    let ran = run_in(&dir, &["run", "hello.clsw", "job", "hello"]);
    assert!(ran.status.success(), "{}", stderr(&ran));
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "Hello World!\n");
    assert!(
        stderr(&ran).is_empty(),
        "static hello must not write stderr: {}",
        stderr(&ran)
    );

    let manifest = include_str!("../Cargo.toml");
    assert_eq!(
        manifest.matches("tag = \"0.11.2\"").count(),
        2,
        "{manifest}"
    );
    assert_eq!(
        manifest.matches("version = \"0.11.2\"").count(),
        2,
        "{manifest}"
    );
    assert!(manifest.contains("tag = \"0.1.3\""));
    assert!(
        !manifest.contains("embed-languages"),
        "Uffda's product grammar feature must stay off"
    );
    let build = include_str!("../build.rs");
    assert!(build.contains("uffda_runtime::embed::rust"));
    assert!(!build.contains("GRAPH_BLOB"));
    let runtime = include_str!("../src/embedded_grammar.rs");
    assert!(!runtime.contains("load_graph"));
    assert!(!runtime.contains("JsrPackages"));
    assert!(!runtime.contains("uffda.lock"));
}

#[test]
// req:compiler-006
fn req_compiler_006_three_modes_run_hello() {
    let source = include_str!("../examples/hello/hello.clsw");
    let dir = temp("embed-hello");
    fs::write(dir.join("hello.clsw"), source).unwrap();

    let from_source = run_in(&dir, &["run", "hello.clsw", "job", "hello"]);
    assert!(from_source.status.success(), "{}", stderr(&from_source));
    assert_eq!(
        String::from_utf8_lossy(&from_source.stdout),
        "Hello World!\n"
    );
    assert!(stderr(&from_source).is_empty(), "{}", stderr(&from_source));

    let compiled = run_in(&dir, &["compile", "hello.clsw"]);
    assert!(compiled.status.success(), "{}", stderr(&compiled));
    let artifact_path = dir.join("hello.clsw.ast");
    let artifact: Json =
        serde_json::from_str(&fs::read_to_string(&artifact_path).unwrap()).unwrap();
    assert!(artifact.get("program").is_none());

    let from_artifact = run_in(&dir, &["run", "hello.clsw.ast", "job", "hello"]);
    assert!(from_artifact.status.success(), "{}", stderr(&from_artifact));
    assert_eq!(
        String::from_utf8_lossy(&from_artifact.stdout),
        "Hello World!\n"
    );
    assert!(
        stderr(&from_artifact).is_empty(),
        "{}",
        stderr(&from_artifact)
    );

    let generated_path = dir.join("programs.rs");
    cslw::embed::rust(cslw::embed::Rust {
        artifact_root: dir.clone(),
        authored_root: None,
        logical_root: String::new(),
        out_file: generated_path.clone(),
    })
    .expect("embed hello artifact");
    let generated = fs::read_to_string(&generated_path).unwrap();
    assert!(generated.contains("include_str!"));
    assert!(generated.contains("fn native_declaration_0()"));
    assert!(generated.contains("hello.clsw"));
    assert!(!generated.contains("serde_json::from_str"));

    let native = native_document(&dir, &generated_path);
    assert_eq!(native, artifact);
}

struct Response {
    status: u16,
    headers: Vec<(String, String)>,
    json: Json,
}

impl std::fmt::Debug for Response {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Response")
            .field("status", &self.status)
            .field("headers", &self.headers)
            .field("json", &self.json)
            .finish()
    }
}

impl Response {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }
}

struct Server {
    child: Child,
    port: u16,
}

impl Server {
    fn start(dir: &Path, args: &[&str]) -> Self {
        let mut child = Command::new(bin())
            .current_dir(dir)
            .args(args)
            .env("HOST_NAME", "127.0.0.1")
            .env("PORT", "0")
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .expect("spawn cslw");
        let mut stderr = child.stderr.take().expect("stderr");
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let mut buf = Vec::new();
            let mut byte = [0u8; 1];
            while stderr.read(&mut byte).unwrap_or(0) == 1 {
                buf.push(byte[0]);
                if buf.ends_with(b"\n") && buf.windows(7).any(|window| window == b"http://") {
                    let _ = tx.send(buf);
                    return;
                }
            }
            let _ = tx.send(buf);
        });
        let banner = rx
            .recv_timeout(Duration::from_secs(15))
            .unwrap_or_else(|_| Vec::new());
        let text = String::from_utf8_lossy(&banner);
        let port = text
            .split("http://127.0.0.1:")
            .nth(1)
            .and_then(|rest| rest.split('/').next())
            .and_then(|port| port.parse().ok())
            .unwrap_or_else(|| panic!("server did not listen: {text}"));
        Self { child, port }
    }

    fn request(
        &self,
        method: &str,
        path: &str,
        content_type: Option<&str>,
        body: Option<&[u8]>,
    ) -> Response {
        let mut stream = TcpStream::connect(("127.0.0.1", self.port)).expect("connect");
        stream.set_nodelay(true).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let mut head =
            format!("{method} {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n");
        if let Some(content_type) = content_type {
            head.push_str(&format!("Content-Type: {content_type}\r\n"));
        }
        if let Some(body) = body {
            head.push_str(&format!("Content-Length: {}\r\n", body.len()));
        }
        head.push_str("\r\n");
        stream.write_all(head.as_bytes()).unwrap();
        stream.flush().unwrap();
        // Kith Server's header read drops any body bytes in that same read.
        // The body has to arrive on a later read, after the headers are consumed.
        if let Some(body) = body {
            thread::sleep(Duration::from_millis(100));
            stream.write_all(body).unwrap();
            stream.flush().unwrap();
        }
        let mut buf = Vec::new();
        let mut tmp = [0u8; 1024];
        loop {
            match stream.read(&mut tmp) {
                Ok(0) => break,
                Ok(count) => buf.extend_from_slice(&tmp[..count]),
                Err(error)
                    if error.kind() == std::io::ErrorKind::WouldBlock
                        || error.kind() == std::io::ErrorKind::TimedOut =>
                {
                    break;
                }
                Err(error) => panic!("{error}"),
            }
        }
        parse_response(&buf)
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn parse_response(bytes: &[u8]) -> Response {
    let text = String::from_utf8_lossy(bytes);
    let (head, body) = text.split_once("\r\n\r\n").unwrap_or((text.as_ref(), ""));
    let mut lines = head.lines();
    let status = lines
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|status| status.parse().ok())
        .unwrap_or_else(|| panic!("status from {text}"));
    let headers = lines
        .filter_map(|line| line.split_once(':'))
        .map(|(name, value)| (name.trim().to_string(), value.trim().to_string()))
        .collect();
    let json = serde_json::from_str(body).unwrap_or(Json::Null);
    Response {
        status,
        headers,
        json,
    }
}

fn finish_child(child: Child, limit: Duration) -> std::process::Output {
    let id = child.id();
    thread::spawn(move || {
        thread::sleep(limit);
        let _ = Command::new("kill").arg(id.to_string()).status();
    });
    child.wait_with_output().expect("wait")
}

fn declaration<'a>(module: &'a Json, kind: &str, name: &str) -> &'a Json {
    module["declarations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|declaration| declaration["kind"] == kind && declaration["name"] == name)
        .unwrap_or_else(|| panic!("missing {kind} {name}"))
}

fn run_in(dir: &std::path::Path, args: &[&str]) -> std::process::Output {
    Command::new(bin())
        .current_dir(dir)
        .args(args)
        .output()
        .expect("run cslw")
}

/// Compile the generated native constructor and return the document it builds.
fn native_document(dir: &Path, generated: &Path) -> Json {
    let host = dir.join("host");
    fs::create_dir_all(host.join("src")).unwrap();
    fs::write(
        host.join("Cargo.toml"),
        r#"
[package]
name = "embed_host"
version = "0.0.0"
edition = "2021"
publish = false

[dependencies]
serde_json = { version = "1", features = ["preserve_order"] }
"#,
    )
    .unwrap();
    let include = generated.display().to_string().replace('\\', "/");
    fs::write(
        host.join("src/main.rs"),
        format!(
            r#"
include!(r"{include}");
fn main() {{
    let modules = native_declarations();
    assert_eq!(modules.len(), 1);
    println!("{{}}", modules[0].1);
}}
"#
        ),
    )
    .unwrap();
    let output = Command::new("cargo")
        .arg("run")
        .arg("--quiet")
        .arg("--manifest-path")
        .arg(host.join("Cargo.toml"))
        .env("CARGO_TARGET_DIR", dir.join("host-target"))
        .output()
        .expect("cargo run embed host");
    assert!(
        output.status.success(),
        "native host failed\nstdout {}\nstderr {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    let line = stdout
        .lines()
        .rev()
        .find(|line| !line.is_empty())
        .expect("native host printed a document");
    serde_json::from_str(line).unwrap_or_else(|error| panic!("{error}: {line}"))
}
