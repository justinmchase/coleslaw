//! Interpret a checked Coleslaw AST into a Kith program.
//!
//! `cslw compile` writes the Coleslaw AST only. `cslw run` loads that AST,
//! calls [`interpret`], then executes the resulting Kith scene. Dispatch is by
//! declaration shape (`application` vs legacy `program`), not by sample name.
//!
//! An application lowers to a scene whose root is the application component.
//! A job lowers to its own component and sends on the mode's service ports.
//! An imported native service contributes its contract and fulfilling
//! component. This module does not interpret service commands, including
//! `@Log`; the receiving component does.

use crate::config::{declarations, expand_pattern, segments};
use crate::error::Error;
use crate::lower::{
    self, assign, bool_lit, call, component, field, goto, handler, import, instance, p_any, p_eq,
    p_sym, p_then, p_var, port, send_self, send_to, send_up, seq, state, str_lit, sym, Prepared,
    PreparedKind,
};
use crate::stdio;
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

#[derive(Clone, Copy, PartialEq, Eq)]
enum ServiceKind {
    Stdio,
    Native,
}

struct ServiceBinding {
    /// Port name on the job (`stdio`, `example`).
    name: String,
    /// Component the scene constructs.
    component: String,
    /// Port type. The contract name when that component fulfills one.
    port_type: String,
    kind: ServiceKind,
}

struct ApplicationModel {
    application: String,
    mode_label: String,
    /// Mode declaration name. It lowers to the mode component.
    mode_name: String,
    /// Name the application constructed the mode with. It is the scene key.
    mode_binding: String,
    /// Job declaration name. It lowers to the job component inside the mode.
    job_name: String,
    /// Mode binding name. It is the mode's port for the job.
    job_binding: String,
    job_label: String,
    start_state: String,
    send: StartSend,
    services: Vec<ServiceBinding>,
    args: Vec<ArgField>,
}

fn interpret_application(module: &Json) -> Result<Prepared, Error> {
    let model = application_model(module)?;
    Ok(Prepared {
        program: application_program(&model)?,
        http_port: String::new(),
        body: Vec::new(),
        kind: PreparedKind::Application,
        mode_component: model.mode_name.clone(),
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
    match text(mode, "modeKind") {
        None | Some("Job") => {}
        Some(_) => return Err(outside("the listed mode is not Job")),
    }
    let Some(mode_name) = text(mode, "name").map(str::to_string) else {
        return Err(outside("the mode has no name"));
    };
    let mode_binding = text(mode_ref, "label")
        .map(str::to_string)
        .unwrap_or_else(|| mode_name.clone());
    let mode_label = text(mode_ref, "label")
        .map(str::to_string)
        .or_else(|| name_attr(mode))
        .unwrap_or_else(|| mode_name.to_ascii_lowercase());
    let jobs_section = section(mode, "jobs")?;
    let [binding] = jobs_section else {
        return Err(outside("the mode does not list exactly one job"));
    };
    let job_path = segments(binding.get("component").unwrap_or(&Json::Null));
    let job_decl_name = job_path.last().map(String::as_str).unwrap_or("");
    let Some(job) = find(module, "job", job_decl_name) else {
        return Err(outside("the listed job is missing"));
    };
    let job_binding = text(binding, "name")
        .map(str::to_string)
        .unwrap_or_else(|| job_decl_name.to_string());
    // `ping = Ping(example)` names the job `ping`. A [Name] attribute is not required.
    let job_label = job_binding.clone();
    let mut services = service_bindings(module, mode)?;
    let arguments = argument_names(binding)?;
    if !arguments.is_empty() {
        services.retain(|service| arguments.iter().any(|name| name == &service.name));
        for name in &arguments {
            if !services.iter().any(|service| service.name == *name) {
                return Err(outside(&format!(
                    "job {job_decl_name} is not constructed with service {name}"
                )));
            }
        }
    }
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
            pattern: field
                .get("pattern")
                .cloned()
                .unwrap_or(json!({"kind": "any"})),
        });
    }
    let states = array(job, "states");
    if states
        .iter()
        .any(|state| state.get("start").and_then(Json::as_bool) != Some(true))
    {
        return Err(outside("the job has a state that is not the start"));
    }
    let Some(start) = states
        .iter()
        .find(|state| state.get("start").and_then(Json::as_bool) == Some(true))
    else {
        return Err(outside("the job has no start state"));
    };
    let Some(start_state) = text(start, "name").map(str::to_string) else {
        return Err(outside("the start state has no name"));
    };
    let send = start_send(start)?;
    if !services.iter().any(|service| service.name == send.port) {
        return Err(outside(&format!(
            "the send port {} is not a bound service",
            send.port
        )));
    }
    Ok(ApplicationModel {
        application: application_name,
        mode_label,
        mode_name,
        mode_binding,
        job_name: job_decl_name.to_string(),
        job_binding,
        job_label,
        start_state,
        send,
        services,
        args,
    })
}

struct StartSend {
    port: String,
    /// Symbol spelling from the send, passed through as the message head.
    command: String,
    /// String template when the send has text. Absent for a symbol-only send.
    template: Option<Json>,
}

/// Lower a start-state `send to <port> @Command …;` as a message on that port.
/// The command symbol is passed through. This interpreter does not interpret
/// particular commands, including `@Log`.
fn start_send(state: &Json) -> Result<StartSend, Error> {
    let body = array(state, "body");
    let [step] = body else {
        return Err(outside("the start state must send exactly one message"));
    };
    if kind(step) != Some("sendTo") {
        return Err(outside("the start state must be a send"));
    }
    let Some(port) = text(step, "port").map(str::to_string) else {
        return Err(outside("the send has no port"));
    };
    let message = array(step, "message");
    let Some(command) = message.first().and_then(symbol_name) else {
        return Err(outside("the send message must start with a symbol"));
    };
    let template = match message.get(1) {
        None => None,
        Some(template)
            if kind(template) == Some("string") || string_literal(template).is_some() =>
        {
            Some(template.clone())
        }
        Some(_) => return Err(outside("the send text must be a string")),
    };
    Ok(StartSend {
        port,
        command,
        template,
    })
}

fn symbol_name(value: &Json) -> Option<String> {
    if kind(value) == Some("symbol") {
        return text(value, "name").map(str::to_string);
    }
    value.as_str().map(str::to_string)
}

fn application_program(model: &ApplicationModel) -> Result<Program, Error> {
    let uses_stdio = model
        .services
        .iter()
        .any(|service| service.kind == ServiceKind::Stdio);
    let mut imports = vec![import("kith:process", &["Process"])];
    if uses_stdio {
        imports.extend(stdio::imports());
    }
    let mut components = Vec::new();
    if uses_stdio {
        components.push(stdio::component_decl());
    }
    components.push(job_component(model));
    components.push(mode_component(model));
    components.push(application_component(model));
    let mut program = Program {
        kind: "program".into(),
        imports,
        exports: vec![Export {
            kind: "export".into(),
            name: "Main".into(),
        }],
        decorators: Vec::new(),
        contracts: Vec::new(),
        components,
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
                        &model.mode_name,
                        Some(&model.mode_binding),
                        vec![instance(
                            &model.job_name,
                            Some(&model.job_binding),
                            model.services.iter().map(service_child).collect(),
                        )],
                    ),
                ],
            ),
        }],
        functions: Vec::new(),
        rules: Vec::new(),
        host_kinds: Vec::new(),
    };
    if model
        .services
        .iter()
        .any(|service| service.kind == ServiceKind::Native)
    {
        crate::native_service::embed(&mut program);
    }
    for import in &program.imports.clone() {
        if import.module_url.starts_with("kith:stdio")
            || import.module_url == "kith:encoding"
            || import.module_url == "kith:data"
        {
            continue;
        }
        builtin::bind(&mut program, &import.module_url, &import.names)
            .map_err(|error| Error::new(error.to_string()))?;
    }
    if uses_stdio {
        stdio::bind(&mut program)?;
    }
    Ok(program)
}

fn service_child(service: &ServiceBinding) -> kith_runtime::ast::Instance {
    match service.kind {
        ServiceKind::Stdio => stdio::child(&service.name),
        ServiceKind::Native => instance(&service.component, Some(&service.name), vec![]),
    }
}

/// The mode is its own component. It runs the job, which is the first behavior
/// a mode has. Later modes are other components with other behavior.
fn mode_component(model: &ApplicationModel) -> kith_runtime::ast::Component {
    let start = model.start_state.as_str();
    let job = model.job_binding.as_str();
    let run = if model.send.template.is_some() {
        handler(
            &["down"],
            p_then(vec![p_eq(json!(start)), p_var("text", "string")]),
            vec![
                send_to(
                    job,
                    seq(vec![
                        str_lit(start),
                        json!({"kind": "reference", "name": "text"}),
                    ]),
                ),
                goto("Running"),
            ],
        )
    } else {
        handler(
            &["down"],
            p_eq(json!(start)),
            vec![send_to(job, str_lit(start)), goto("Running")],
        )
    };
    component(
        &model.mode_name,
        Vec::new(),
        vec![port(job, &model.job_name)],
        vec![
            state("Idle", true, vec![run]),
            state(
                "Running",
                false,
                vec![
                    handler(
                        &["up"],
                        p_eq(json!("Pushed")),
                        vec![send_up(str_lit("Pushed")), goto("Idle")],
                    ),
                    handler(
                        &["up"],
                        p_then(vec![p_eq(json!("Error")), p_var("reason", "any")]),
                        vec![
                            send_up(seq(vec![
                                str_lit("Error"),
                                json!({"kind": "reference", "name": "reason"}),
                            ])),
                            goto("Idle"),
                        ],
                    ),
                ],
            ),
        ],
    )
}

/// The job is its own component, inside the mode. The start state sends the
/// source command on the bound service port. The command spelling is not inspected.
fn job_component(model: &ApplicationModel) -> kith_runtime::ast::Component {
    let start = model.start_state.as_str();
    let port_name = model.send.port.as_str();
    let command = model.send.command.as_str();
    let ports = model
        .services
        .iter()
        .map(|service| port(&service.name, &service.port_type))
        .collect();
    let (fields, start_handler) = if model.send.template.is_some() {
        (
            vec![field("text", None)],
            handler(
                &["down"],
                p_then(vec![p_eq(json!(start)), p_var("text", "string")]),
                vec![
                    assign("text", json!({"kind": "reference", "name": "text"})),
                    send_to(
                        port_name,
                        seq(vec![
                            str_lit(command),
                            json!({"kind": "reference", "name": "text"}),
                        ]),
                    ),
                    goto("Await"),
                ],
            ),
        )
    } else {
        (
            Vec::new(),
            handler(
                &["down"],
                p_eq(json!(start)),
                vec![send_to(port_name, str_lit(command)), goto("Await")],
            ),
        )
    };
    component(
        &model.job_name,
        fields,
        ports,
        vec![
            state("Idle", true, vec![start_handler]),
            state(
                "Await",
                false,
                vec![
                    handler(
                        &["up"],
                        p_eq(json!("Pushed")),
                        vec![send_up(str_lit("Pushed")), goto("Idle")],
                    ),
                    handler(
                        &["up"],
                        p_then(vec![p_eq(json!("Error")), p_var("reason", "any")]),
                        vec![
                            send_up(seq(vec![
                                str_lit("Error"),
                                json!({"kind": "reference", "name": "reason"}),
                            ])),
                            goto("Idle"),
                        ],
                    ),
                ],
            ),
        ],
    )
}

fn application_component(model: &ApplicationModel) -> kith_runtime::ast::Component {
    let start = model.start_state.as_str();
    let mode = model.mode_binding.as_str();
    let forward = if model.send.template.is_some() {
        handler(
            &["down"],
            p_then(vec![p_eq(json!(start)), p_var("text", "string")]),
            vec![
                send_to(
                    mode,
                    seq(vec![
                        str_lit(start),
                        json!({"kind": "reference", "name": "text"}),
                    ]),
                ),
                goto("Running"),
            ],
        )
    } else {
        handler(
            &["down"],
            p_eq(json!(start)),
            vec![send_to(mode, str_lit(start)), goto("Running")],
        )
    };
    component(
        &model.application,
        vec![field("argv", None), field("ready", Some(bool_lit(false)))],
        vec![port("proc", "Process"), port(mode, &model.mode_name)],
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
                    forward,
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
                "Running",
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
                            lower::expr(call("print", vec![str_lit("service send failed\n")])),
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
    let Some(template) = &model.send.template else {
        return Ok(json!(model.start_state));
    };
    let greeting = apply_format(template, &Json::Object(bindings));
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
            Ok(pattern.get("expression").cloned().unwrap_or(Json::Null))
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

fn apply_format(template: &Json, values: &Json) -> String {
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
                    part.as_str().map(str::to_string).or_else(|| {
                        part.get("value")
                            .and_then(Json::as_f64)
                            .map(|n| n.to_string())
                    })
                })
                .collect::<String>()
        })
        .filter(|text| !text.is_empty())
}

fn argument_names(binding: &Json) -> Result<Vec<String>, Error> {
    let Some(arguments) = binding.get("arguments").and_then(Json::as_array) else {
        return Ok(Vec::new());
    };
    let mut names = Vec::new();
    for argument in arguments {
        let Some(name) = reference_name(argument) else {
            return Err(outside("the job argument is not a service binding"));
        };
        names.push(name);
    }
    Ok(names)
}

fn reference_name(value: &Json) -> Option<String> {
    match kind(value) {
        Some("reference") | Some("identifier") => text(value, "name").map(str::to_string),
        _ => value.as_str().map(str::to_string),
    }
}

fn service_bindings(module: &Json, mode: &Json) -> Result<Vec<ServiceBinding>, Error> {
    let mut bindings = Vec::new();
    for binding in section(mode, "services")? {
        let type_path = segments(binding.get("component").unwrap_or(&Json::Null));
        let type_name = type_path.last().map(String::as_str).unwrap_or("");
        let Some(name) = text(binding, "name") else {
            return Err(outside("a service binding has no name"));
        };
        if type_name == stdio::KIND {
            bindings.push(ServiceBinding {
                name: name.to_string(),
                component: stdio::KIND.into(),
                port_type: stdio::KIND.into(),
                kind: ServiceKind::Stdio,
            });
            continue;
        }
        let Some(specifier) = imported_specifier(module, type_name) else {
            return Err(outside(&format!(
                "service {type_name} is not Stdio or an imported native module"
            )));
        };
        if !is_example_module(specifier) {
            return Err(outside(&format!(
                "native module {specifier} is not embedded"
            )));
        }
        if type_name != crate::native_service::SERVICE && type_name != crate::native_service::MOCK {
            return Err(outside(&format!(
                "native module {specifier} does not embed {type_name}"
            )));
        }
        let fulfills = if type_name == crate::native_service::SERVICE {
            crate::native_service::service().fulfills
        } else {
            crate::native_service::mock().fulfills
        };
        let port_type = fulfills
            .first()
            .cloned()
            .unwrap_or_else(|| type_name.to_string());
        bindings.push(ServiceBinding {
            name: name.to_string(),
            component: type_name.to_string(),
            port_type,
            kind: ServiceKind::Native,
        });
    }
    Ok(bindings)
}

fn imported_specifier<'a>(module: &'a Json, name: &str) -> Option<&'a str> {
    declarations(module).find_map(|declaration| {
        if kind(declaration) != Some("import") {
            return None;
        }
        let names = array(declaration, "names");
        if names.iter().any(|item| item.as_str() == Some(name)) {
            text(declaration, "moduleUrl")
        } else {
            None
        }
    })
}

fn is_example_module(specifier: &str) -> bool {
    specifier == crate::native_service::MODULE
        || specifier == "example.cslw"
        || specifier.ends_with("/example.cslw")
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
