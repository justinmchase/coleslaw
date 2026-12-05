//! Interpret a checked Coleslaw AST into a Kith program.
//!
//! `cslw compile` writes the Coleslaw AST only. `cslw run` loads that AST,
//! calls [`interpret`], then executes the resulting Kith scene. Dispatch is by
//! declaration shape (`application` vs legacy `program`), not by sample name.

use crate::config::{declarations, expand_pattern, segments};
use crate::error::Error;
use crate::lower::{
    self, assign, bool_lit, call, component, field, goto, handler, import, instance, p_any, p_eq,
    p_sym, p_then, p_var, port, send_self, send_to, seq, state, str_lit, sym, Prepared, PreparedKind,
};
use kith_runtime::ast::{Export, Program, Scene};
use kith_runtime::builtin;
use serde_json::{json, Value as Json};

pub const OUTSIDE: &str = "this program is outside the interpreted Coleslaw scene";

/// Turn a checked Coleslaw module AST into a runnable Kith program.
pub fn interpret(module: &Json) -> Result<Prepared, Error> {
    if has_kind(module, "application") {
        return interpret_application(module);
    }
    if has_kind(module, "program") {
        return lower::prepare_program(module);
    }
    Err(Error::new(format!(
        "{OUTSIDE}: the module declares neither an application nor a program"
    )))
}

fn has_kind(module: &Json, expected: &str) -> bool {
    declarations(module).any(|declaration| kind(declaration) == Some(expected))
}

struct ArgField {
    name: String,
    flags: Vec<String>,
    optional: bool,
    default: Json,
    pattern: Json,
}

struct ApplicationModel {
    application: String,
    mode_label: String,
    job_label: String,
    start_state: String,
    /// String template from `@Log` / `@Write` (Uffda string-pattern AST).
    format_template: Json,
    /// `@Log` appends a newline; `@Write` does not.
    append_newline: bool,
    args: Vec<ArgField>,
}

fn interpret_application(module: &Json) -> Result<Prepared, Error> {
    let model = application_model(module)?;
    Ok(Prepared {
        program: application_program(&model)?,
        http_port: String::new(),
        body: Vec::new(),
        kind: PreparedKind::Application,
    })
}

fn application_model(module: &Json) -> Result<ApplicationModel, Error> {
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
            pattern: field.get("pattern").cloned().unwrap_or(json!({"kind": "any"})),
        });
    }
    let states = array(job, "states");
    let Some(start) = states
        .iter()
        .find(|state| state.get("start").and_then(Json::as_bool) == Some(true))
    else {
        return Err(outside("the job has no start state"));
    };
    let Some(start_state) = text(start, "name").map(str::to_string) else {
        return Err(outside("the start state has no name"));
    };
    let (format_template, append_newline) = greet_format(start)?;
    Ok(ApplicationModel {
        application: application_name,
        mode_label,
        job_label,
        start_state,
        format_template,
        append_newline,
        args,
    })
}

fn greet_format(state: &Json) -> Result<(Json, bool), Error> {
    let body = array(state, "body");
    let [step] = body else {
        return Err(outside("the start state must send exactly one message"));
    };
    if kind(step) != Some("sendTo") || text(step, "port") != Some("stdio") {
        return Err(outside("the start state must send to stdio"));
    }
    let message = array(step, "message");
    let Some(command) = message.first() else {
        return Err(outside("the stdio send has no message"));
    };
    let append_newline = if is_symbol(command, "Log") || is_symbol(command, "Err") {
        true
    } else if is_symbol(command, "Write") {
        false
    } else {
        return Err(outside("the stdio send must @Log, @Write, or @Err"));
    };
    let Some(template) = message.get(1) else {
        return Err(outside("the stdio send has no text"));
    };
    if kind(template) != Some("string") && string_literal(template).is_none() {
        return Err(outside("the stdio send text must be a string"));
    }
    Ok((template.clone(), append_newline))
}

fn is_symbol(value: &Json, name: &str) -> bool {
    (kind(value) == Some("symbol") && text(value, "name") == Some(name))
        || value.as_str() == Some(name)
}

fn application_program(model: &ApplicationModel) -> Result<Program, Error> {
    let mut program = Program {
        kind: "program".into(),
        imports: vec![
            import("kith:process", &["Process"]),
            // Stdio's live component owns stdin/stdout/stderr. Coleslaw source
            // never imports kith:stdio; the interpreter binds the streams under
            // the ambient Stdio service.
            import("kith:stdio", &["Stdin", "Stdout", "Stderr"]),
            import("kith:encoding", &["utf8_encode"]),
        ],
        exports: vec![Export {
            kind: "export".into(),
            name: "Main".into(),
        }],
        decorators: Vec::new(),
        contracts: Vec::new(),
        components: vec![stdio_component(), application_component(model)],
        scenes: vec![Scene {
            kind: "scene".into(),
            name: "Main".into(),
            parameters: Vec::new(),
            attributes: Vec::new(),
            metadata: Default::default(),
            root: instance(
                &model.application,
                None,
                vec![
                    instance("Process", Some("proc"), vec![]),
                    instance(
                        "Stdio",
                        Some("stdio"),
                        vec![
                            instance("Stdin", Some("stdin"), vec![]),
                            instance("Stdout", Some("stdout"), vec![]),
                            instance("Stderr", Some("stderr"), vec![]),
                        ],
                    ),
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
    Ok(program)
}

/// Coleslaw's ambient Stdio service: one component with stdin, stdout, and
/// stderr ports. `@Log` / `@Write` / `@Err` / `@ReadLine` are the surface;
/// the streams underneath are Kith edges the Coleslaw source never names.
fn stdio_component() -> kith_runtime::ast::Component {
    component(
        "Stdio",
        Vec::new(),
        vec![
            port("stdin", "Stdin"),
            port("stdout", "Stdout"),
            port("stderr", "Stderr"),
        ],
        vec![state(
            "Ready",
            true,
            vec![
                handler(
                    &["down"],
                    p_then(vec![p_eq(json!("Log")), p_var("text", "string")]),
                    vec![send_to(
                        "stdout",
                        seq(vec![
                            str_lit("Push"),
                            call(
                                "utf8_encode",
                                vec![json!({"kind": "reference", "name": "text"})],
                            ),
                        ]),
                    )],
                ),
                handler(
                    &["down"],
                    p_then(vec![p_eq(json!("Write")), p_var("text", "string")]),
                    vec![send_to(
                        "stdout",
                        seq(vec![
                            str_lit("Push"),
                            call(
                                "utf8_encode",
                                vec![json!({"kind": "reference", "name": "text"})],
                            ),
                        ]),
                    )],
                ),
                handler(
                    &["down"],
                    p_then(vec![p_eq(json!("Err")), p_var("text", "string")]),
                    vec![send_to(
                        "stderr",
                        seq(vec![
                            str_lit("Push"),
                            call(
                                "utf8_encode",
                                vec![json!({"kind": "reference", "name": "text"})],
                            ),
                        ]),
                    )],
                ),
                handler(
                    &["down"],
                    p_eq(json!("ReadLine")),
                    vec![send_to("stdin", seq(vec![str_lit("Pull")]))],
                ),
                handler(
                    &["up"],
                    p_eq(json!("Pushed")),
                    vec![lower::send_up(str_lit("Pushed"))],
                ),
                handler(
                    &["up"],
                    p_then(vec![p_eq(json!("Error")), p_var("reason", "any")]),
                    vec![lower::send_up(seq(vec![
                        str_lit("Error"),
                        json!({"kind": "reference", "name": "reason"}),
                    ]))],
                ),
            ],
        )],
    )
}

fn application_component(model: &ApplicationModel) -> kith_runtime::ast::Component {
    let start = model.start_state.as_str();
    let log_command = if model.append_newline {
        "Log"
    } else {
        "Write"
    };
    component(
        &model.application,
        vec![
            field("argv", None),
            field("greeting", None),
            field("ready", Some(bool_lit(false))),
        ],
        vec![port("proc", "Process"), port("stdio", "Stdio")],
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
                        p_then(vec![p_eq(json!(start)), p_var("greeting", "string")]),
                        vec![
                            assign("greeting", json!({"kind": "reference", "name": "greeting"})),
                            send_to(
                                "stdio",
                                seq(vec![
                                    str_lit(log_command),
                                    json!({"kind": "reference", "name": "greeting"}),
                                ]),
                            ),
                            goto("Writing"),
                        ],
                    ),
                    handler(
                        &["down"],
                        p_then(vec![p_eq(json!("Invalid")), p_var("message", "string")]),
                        vec![
                            lower::expr(call(
                                "print",
                                vec![json!({"kind": "reference", "name": "message"})],
                            )),
                            send_to("proc", seq(vec![sym("Exit"), lower::num(2.0)])),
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
                            send_to("proc", seq(vec![sym("Exit"), lower::num(0.0)])),
                            goto("Stopped"),
                        ],
                    ),
                    handler(
                        &["up"],
                        p_then(vec![p_eq(json!("Error")), p_var("reason", "any")]),
                        vec![
                            lower::expr(call("print", vec![str_lit("stdio write failed\n")])),
                            send_to("proc", seq(vec![sym("Exit"), lower::num(1.0)])),
                            goto("Stopped"),
                        ],
                    ),
                ],
            ),
            state("Stopped", false, vec![handler(&["self"], p_any(), vec![])]),
        ],
    )
}

/// Resolve Application argv (mode → job → Args) and build the start-state line.
pub fn select_message(module: &Json, argv: &[String]) -> Result<Json, Error> {
    let model = application_model(module)?;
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
    let values = match bind_args(module, &model.args, rest) {
        Ok(values) => values,
        Err(message) => return Ok(json!(["Invalid", message])),
    };
    let mut bindings = serde_json::Map::new();
    for field in &model.args {
        if let Some(value) = values.get(&field.name) {
            bindings.insert(field.name.clone(), value.clone());
        }
    }
    if let Some(punctuation) = bindings.get("punctuation") {
        bindings.insert("mark".into(), Json::String(mark_for(punctuation).into()));
    }
    let greeting = apply_format(
        &model.format_template,
        &Json::Object(bindings),
        model.append_newline,
    );
    Ok(json!([model.start_state, greeting]))
}

fn bind_args(module: &Json, fields: &[ArgField], argv: &[String]) -> Result<Json, String> {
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
        let value = match_arg_pattern(module, &field.pattern, raw)?;
        values.insert(field.name.clone(), value);
        let _ = field.optional;
    }
    Ok(Json::Object(values))
}

fn match_arg_pattern(module: &Json, pattern: &Json, raw: &str) -> Result<Json, String> {
    let expanded = expand_pattern(pattern, module).map_err(|error| error.to_string())?;
    match_expanded(&expanded, raw)
}

fn match_expanded(pattern: &Json, raw: &str) -> Result<Json, String> {
    match kind(pattern) {
        Some("or") => {
            let mut last = format!("{raw:?} does not match");
            for arm in array(pattern, "patterns") {
                match match_expanded(arm, raw) {
                    Ok(value) => return Ok(value),
                    Err(error) => last = error,
                }
            }
            Err(last)
        }
        Some("projection") => {
            let matched = match_expanded(pattern.get("pattern").unwrap_or(&Json::Null), raw)?;
            let _ = matched;
            Ok(pattern
                .get("expression")
                .cloned()
                .unwrap_or(Json::Null))
        }
        Some("insensitive") => {
            let inner = pattern.get("pattern").unwrap_or(&Json::Null);
            let expected = spelling(inner).ok_or_else(|| {
                "Insensitive<> applies only when the nested pattern has a spelling".to_string()
            })?;
            if raw.eq_ignore_ascii_case(&expected) {
                Ok(inner.clone())
            } else {
                Err(format!("{raw:?} does not match Insensitive<{expected}>"))
            }
        }
        Some("brand") => {
            let expected = text(pattern, "symbol").unwrap_or("");
            if raw == expected {
                Ok(pattern.clone())
            } else {
                Err(format!("{raw:?} does not match @{expected}"))
            }
        }
        Some("type") if text(pattern, "type") == Some("string") => Ok(Json::String(raw.into())),
        Some("any") => Ok(Json::String(raw.into())),
        Some("resolve") => Err(format!(
            "unknown named shape {}",
            text(pattern, "name").unwrap_or("<shape>")
        )),
        _ => Err(format!("{raw:?} does not match the argument shape")),
    }
}

fn spelling(pattern: &Json) -> Option<String> {
    match kind(pattern)? {
        "brand" => text(pattern, "symbol").map(str::to_string),
        "equal" => pattern
            .pointer("/value/value")
            .and_then(Json::as_str)
            .map(str::to_string)
            .or_else(|| string_literal(pattern.get("value")?)),
        "symbol" => text(pattern, "name").map(str::to_string),
        "string" => string_literal(pattern),
        _ => None,
    }
}

fn mark_for(value: &Json) -> &'static str {
    let name = value
        .get("name")
        .and_then(Json::as_str)
        .or_else(|| value.as_str())
        .unwrap_or("Exclamation");
    match name {
        "Question" => "?",
        "ExclamationQuestion" => "!?",
        _ => "!",
    }
}

fn apply_format(template: &Json, values: &Json, append_newline: bool) -> String {
    let mut out = String::new();
    if let Some(parts) = template.get("values").and_then(Json::as_array) {
        for part in parts {
            if let Some(text) = part.as_str() {
                out.push_str(text);
            } else if kind(part) == Some("reference") {
                let name = text(part, "name").unwrap_or("");
                out.push_str(&binding_text(values.get(name)));
            }
        }
    } else if let Some(text) = string_literal(template) {
        out = text;
    }
    if append_newline && !out.ends_with('\n') {
        out.push('\n');
    }
    out
}

fn binding_text(value: Option<&Json>) -> String {
    match value {
        Some(Json::String(text)) => text.clone(),
        Some(value) if kind(value) == Some("symbol") => {
            text(value, "name").unwrap_or("").to_string()
        }
        Some(value) if kind(value) == Some("string") => string_literal(value).unwrap_or_default(),
        Some(value) => value.as_str().unwrap_or("").to_string(),
        None => String::new(),
    }
}

fn string_literal(value: &Json) -> Option<String> {
    if let Some(text) = value.as_str() {
        return Some(text.to_string());
    }
    value
        .get("values")
        .and_then(Json::as_array)
        .map(|values| {
            values
                .iter()
                .filter_map(|part| {
                    part.as_str()
                        .map(str::to_string)
                        .or_else(|| part.get("value").and_then(Json::as_f64).map(|n| n.to_string()))
                })
                .collect::<String>()
        })
        .filter(|text| !text.is_empty())
}

fn outside(reason: &str) -> Error {
    Error::new(format!("{OUTSIDE}: {reason}"))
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
