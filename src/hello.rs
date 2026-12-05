//! Lower and drive `examples/hello/hello.clsw`.
//!
//! Application argv selects the mode, then the job; remaining argv fills
//! `[Arg …]` fields. Greet writes through `kith:stdio` Stdout.

use crate::config::declarations;
use crate::error::Error;
use crate::lower::{
    assign, bool_lit, call, component, field, goto, handler, import, instance, p_any, p_eq, p_sym,
    p_then, p_var, port, send_self, send_to, seq, state, str_lit, sym, Prepared,
};
use kith_runtime::ast::{Export, Program, Scene};
use kith_runtime::builtin;
use serde_json::{json, Value as Json};

pub const OUTSIDE_HELLO: &str = "this program is outside the lowered hello scene";

pub fn is_hello(module: &Json) -> bool {
    of_kind(module, "application")
        .iter()
        .any(|application| text(application, "name") == Some("HelloApplication"))
}

pub fn prepare(module: &Json) -> Result<Prepared, Error> {
    let model = model(module)?;
    Ok(Prepared {
        program: program(&model)?,
        http_port: String::new(),
        body: Vec::new(),
        kind: crate::lower::PreparedKind::Hello,
    })
}

struct ArgField {
    name: String,
    flags: Vec<String>,
    optional: bool,
    default: Json,
}

struct Model {
    application: String,
    mode_name: String,
    mode_label: String,
    job_name: String,
    job_label: String,
    args: Vec<ArgField>,
}

fn model(module: &Json) -> Result<Model, Error> {
    let applications = of_kind(module, "application");
    let [application] = applications.as_slice() else {
        return Err(outside(
            "the module does not declare exactly one application",
        ));
    };
    let Some(application_name) = text(application, "name").map(str::to_string) else {
        return Err(outside("the application has no name"));
    };
    let modes = array(application, "modes");
    let [mode_ref] = modes else {
        return Err(outside("the application does not list exactly one mode"));
    };
    let mode_path = segments(mode_ref.get("mode").unwrap_or(&Json::Null));
    let Some(mode) = find(
        module,
        "mode",
        mode_path.last().map(String::as_str).unwrap_or(""),
    ) else {
        return Err(outside("the listed mode is missing"));
    };
    if text(mode, "modeKind") != Some("Job") {
        return Err(outside("the listed mode is not Job"));
    }
    let mode_label =
        name_attr(mode).unwrap_or_else(|| text(mode, "name").unwrap_or("job").to_ascii_lowercase());
    let jobs_section = section(mode, "jobs")?;
    let [binding] = jobs_section else {
        return Err(outside("the mode does not list exactly one job"));
    };
    let job_path = segments(binding.get("component").unwrap_or(&Json::Null));
    let job_decl_name = job_path.last().map(String::as_str).unwrap_or("");
    let Some(job) = find(module, "job", job_decl_name) else {
        return Err(outside("the listed job is missing"));
    };
    let job_label = name_attr(job).unwrap_or_else(|| job_decl_name.to_ascii_lowercase());
    let mut args = Vec::new();
    for field in array(job, "fields") {
        let Some(name) = text(field, "name") else {
            continue;
        };
        let mut optional = false;
        let mut flags = Vec::new();
        for attribute in array(field, "attributes") {
            if text(attribute, "name") != Some("Arg") {
                continue;
            }
            optional = attribute
                .get("optional")
                .and_then(Json::as_bool)
                .unwrap_or(false);
            flags = array(attribute, "flags")
                .iter()
                .filter_map(Json::as_str)
                .map(str::to_string)
                .collect();
        }
        if flags.is_empty() {
            return Err(outside(&format!("job field {name} has no Arg flags")));
        }
        args.push(ArgField {
            name: name.to_string(),
            flags,
            optional,
            default: field.get("init").cloned().unwrap_or(Json::Null),
        });
    }
    let states = array(job, "states");
    let [state] = states else {
        return Err(outside("the job does not declare exactly one state"));
    };
    if text(state, "name") != Some("Greet")
        || state.get("start").and_then(Json::as_bool) != Some(true)
    {
        return Err(outside("the job start state is not Greet"));
    }
    Ok(Model {
        application: application_name,
        mode_name: text(mode, "name").unwrap_or("JobMode").to_string(),
        mode_label,
        job_name: job_decl_name.to_string(),
        job_label,
        args,
    })
}

fn program(model: &Model) -> Result<Program, Error> {
    let mut program = Program {
        kind: "program".into(),
        imports: vec![
            import("kith:process", &["Process"]),
            import("kith:stdio", &["Stdout"]),
            import("kith:encoding", &["utf8_encode"]),
        ],
        exports: vec![Export {
            kind: "export".into(),
            name: "Main".into(),
        }],
        decorators: Vec::new(),
        contracts: Vec::new(),
        components: vec![application_component(model)],
        scenes: vec![Scene {
            kind: "scene".into(),
            name: "Main".into(),
            parameters: Vec::new(),
            attributes: Vec::new(),
            metadata: Default::default(),
            root: instance(
                "HelloApplication",
                None,
                vec![
                    instance("Process", Some("proc"), vec![]),
                    instance("Stdout", Some("stdout"), vec![]),
                ],
            ),
        }],
        functions: Vec::new(),
        rules: Vec::new(),
        host_kinds: Vec::new(),
    };
    for import in &program.imports.clone() {
        builtin::bind(&mut program, &import.module_url, &import.names)
            .map_err(|error| Error::new(error.to_string()))?;
    }
    let _ = model;
    Ok(program)
}

fn application_component(model: &Model) -> kith_runtime::ast::Component {
    let _ = model;
    component(
        "HelloApplication",
        vec![
            field("argv", None),
            field("greeting", None),
            field("ready", Some(bool_lit(false))),
        ],
        vec![port("proc", "Process"), port("stdout", "Stdout")],
        vec![
            state(
                "Start",
                true,
                vec![handler(
                    &["init"],
                    json!({"kind": "any"}),
                    vec![send_to("proc", seq(vec![sym("Argv")])), goto("Wait")],
                )],
            ),
            state(
                "Wait",
                false,
                vec![handler(
                    &["up"],
                    p_then(vec![p_sym("Argv"), p_var("argv", "any")]),
                    vec![
                        assign("argv", json!({"kind": "reference", "name": "argv"})),
                        assign("ready", bool_lit(true)),
                        send_self(str_lit("Select")),
                        goto("Select"),
                    ],
                )],
            ),
            state(
                "Select",
                false,
                vec![
                    handler(&["self"], p_eq(json!("Select")), vec![]),
                    handler(
                        &["down"],
                        p_then(vec![p_eq(json!("Greet")), p_var("greeting", "string")]),
                        vec![
                            assign("greeting", json!({"kind": "reference", "name": "greeting"})),
                            // Stdout speaks string commands, not registry symbols.
                            send_to(
                                "stdout",
                                seq(vec![
                                    str_lit("Push"),
                                    call(
                                        "utf8_encode",
                                        vec![json!({"kind": "reference", "name": "greeting"})],
                                    ),
                                ]),
                            ),
                            goto("Writing"),
                        ],
                    ),
                    handler(
                        &["down"],
                        p_then(vec![p_eq(json!("Invalid")), p_var("message", "string")]),
                        vec![
                            crate::lower::expr(call(
                                "print",
                                vec![json!({"kind": "reference", "name": "message"})],
                            )),
                            send_to("proc", seq(vec![sym("Exit"), crate::lower::num(2.0)])),
                            goto("Stopped"),
                        ],
                    ),
                ],
            ),
            state(
                "Writing",
                false,
                vec![
                    handler(
                        &["up"],
                        p_eq(json!("Pushed")),
                        vec![
                            send_to("proc", seq(vec![sym("Exit"), crate::lower::num(0.0)])),
                            goto("Stopped"),
                        ],
                    ),
                    handler(
                        &["up"],
                        p_then(vec![p_eq(json!("Error")), p_var("reason", "any")]),
                        vec![
                            crate::lower::expr(call(
                                "print",
                                vec![str_lit("stdout push failed\n")],
                            )),
                            send_to("proc", seq(vec![sym("Exit"), crate::lower::num(1.0)])),
                            goto("Stopped"),
                        ],
                    ),
                ],
            ),
            state("Stopped", false, vec![handler(&["self"], p_any(), vec![])]),
        ],
    )
}

/// Resolve mode → job → Arg fields from argv and build the greeting line.
pub fn select_message(module: &Json, argv: &[String]) -> Result<Json, Error> {
    let model = model(module)?;
    let mut rest = argv;
    let mode = rest.first().map(String::as_str).unwrap_or("");
    if mode.is_empty() {
        return Ok(json!([
            "Invalid",
            format!("missing mode; expected one of: {}", model.mode_label)
        ]));
    }
    if mode != model.mode_label {
        return Ok(json!([
            "Invalid",
            format!(
                "unknown mode {mode:?}; expected one of: {}",
                model.mode_label
            )
        ]));
    }
    rest = &rest[1..];
    let job = rest.first().map(String::as_str).unwrap_or("");
    if job.is_empty() {
        return Ok(json!([
            "Invalid",
            format!("missing job; expected one of: {}", model.job_label)
        ]));
    }
    if job != model.job_label {
        return Ok(json!([
            "Invalid",
            format!("unknown job {job:?}; expected one of: {}", model.job_label)
        ]));
    }
    rest = &rest[1..];
    let values = match bind_args(&model.args, rest) {
        Ok(values) => values,
        Err(message) => return Ok(json!(["Invalid", message])),
    };
    let name = string_value(values.get("name")).unwrap_or_else(|| "World".into());
    let mark = mark_for(values.get("punctuation").unwrap_or(&Json::Null));
    let greeting = format!("Hello {name}{mark}\n");
    let _ = (&model.application, &model.mode_name, &model.job_name);
    Ok(json!(["Greet", greeting]))
}

fn bind_args(fields: &[ArgField], argv: &[String]) -> Result<Json, String> {
    let mut values = serde_json::Map::new();
    for field in fields {
        values.insert(field.name.clone(), field.default.clone());
    }
    let mut index = 0;
    while index < argv.len() {
        let flag = &argv[index];
        let (long, short) = if let Some(name) = flag.strip_prefix("--") {
            (Some(name), None)
        } else if let Some(name) = flag.strip_prefix('-') {
            if name.len() == 1 {
                (None, Some(name))
            } else {
                return Err(format!("unknown flag {flag}"));
            }
        } else {
            return Err(format!("unexpected argument {flag}"));
        };
        let Some(field) = fields.iter().find(|field| {
            field.flags.iter().any(|candidate| match (long, short) {
                (Some(name), _) => candidate == name,
                (_, Some(name)) => candidate == name,
                _ => false,
            })
        }) else {
            return Err(format!("unknown flag {flag}"));
        };
        index += 1;
        let Some(raw) = argv.get(index) else {
            return Err(format!("flag {flag} requires a value"));
        };
        index += 1;
        let value = match field.name.as_str() {
            "punctuation" => match_punctuation(raw)?,
            _ => Json::String(raw.clone()),
        };
        values.insert(field.name.clone(), value);
        let _ = field.optional;
    }
    Ok(Json::Object(values))
}

fn match_punctuation(raw: &str) -> Result<Json, String> {
    let lower = raw.to_ascii_lowercase();
    let name = match lower.as_str() {
        "exclamation" => "Exclamation",
        "question" => "Question",
        "exclamationquestion" => "ExclamationQuestion",
        _ => {
            return Err(format!(
                "punctuation {raw:?} does not match Punctuation (Exclamation|Question|ExclamationQuestion)"
            ))
        }
    };
    Ok(json!({"kind": "symbol", "name": name}))
}

fn mark_for(value: &Json) -> &'static str {
    let name = value
        .get("name")
        .and_then(Json::as_str)
        .or_else(|| value.as_str())
        .unwrap_or("Exclamation");
    match name {
        "Question" | "question" => "?",
        "ExclamationQuestion" | "exclamationquestion" => "!?",
        _ => "!",
    }
}

fn string_value(value: Option<&Json>) -> Option<String> {
    let value = value?;
    if let Some(text) = value.as_str() {
        return Some(text.to_string());
    }
    value
        .get("values")
        .and_then(Json::as_array)
        .and_then(|values| values.first())
        .and_then(Json::as_str)
        .map(str::to_string)
}

fn outside(reason: &str) -> Error {
    Error::new(format!("{OUTSIDE_HELLO}: {reason}"))
}

fn of_kind<'a>(module: &'a Json, expected: &str) -> Vec<&'a Json> {
    declarations(module)
        .filter(|declaration| kind(declaration) == Some(expected))
        .collect()
}

fn find<'a>(module: &'a Json, expected: &str, name: &str) -> Option<&'a Json> {
    of_kind(module, expected)
        .into_iter()
        .find(|declaration| text(declaration, "name") == Some(name))
}

fn section<'a>(mode: &'a Json, name: &str) -> Result<&'a [Json], Error> {
    let Some(found) = array(mode, "sections")
        .iter()
        .find(|section| text(section, "name") == Some(name))
    else {
        return Err(outside(&format!("the mode has no {name} section")));
    };
    Ok(array(found, "bindings"))
}

fn name_attr(declaration: &Json) -> Option<String> {
    array(declaration, "attributes")
        .iter()
        .find(|attribute| text(attribute, "name") == Some("Name"))
        .and_then(|attribute| {
            array(attribute, "args")
                .first()
                .and_then(|arg| {
                    arg.get("values")
                        .and_then(Json::as_array)
                        .and_then(|values| values.first())
                        .and_then(Json::as_str)
                        .or_else(|| arg.as_str())
                })
                .map(str::to_string)
        })
}

fn segments(value: &Json) -> Vec<String> {
    value
        .get("segments")
        .and_then(Json::as_array)
        .into_iter()
        .flatten()
        .filter_map(Json::as_str)
        .map(str::to_string)
        .collect()
}

fn array<'a>(value: &'a Json, key: &str) -> &'a [Json] {
    value
        .get(key)
        .and_then(Json::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[])
}

fn kind(value: &Json) -> Option<&str> {
    value.get("kind").and_then(Json::as_str)
}

fn text<'a>(value: &'a Json, key: &str) -> Option<&'a str> {
    value.get(key).and_then(Json::as_str)
}
