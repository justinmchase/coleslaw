//! Interpret a legacy `program` Coleslaw AST (the counter scene) into Kith.
//!
//! Called from [`crate::interpret`] when the module declares a `program`.
//! The scene asks Process for argv and env, Clock for one instant per save
//! attempt, Store for the current document, and Server for the one route.
//! It does not construct Timer and it does not call `(id)`.

use crate::config::{declaration, declarations, segments};
use crate::error::Error;
use kith_runtime::ast::{
    Component, ConstructArg, Export, Field, Handler, Import, Instance, Port, Program, Scene, State,
    Statement,
};
use kith_runtime::builtin;
use serde_json::{json, Value as Json};

pub const OUTSIDE: &str = "this program is outside the interpreted Coleslaw scene";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PreparedKind {
    Counter,
    Application,
}

pub struct Prepared {
    pub program: Program,
    pub http_port: String,
    pub body: Vec<BodyField>,
    pub kind: PreparedKind,
    /// Mode component the scene nests under the application.
    pub mode_component: String,
}

pub struct BodyField {
    pub name: String,
    pub type_name: String,
}

struct DomainField {
    name: String,
    initial: Json,
}

struct Model {
    aggregate: String,
    identity: String,
    fields: Vec<DomainField>,
    command: String,
    command_pattern: Json,
    event: String,
    emit: Json,
    sets: Vec<(String, Json)>,
    state_name: String,
    port: String,
    identity_expr: Json,
    payload_expr: Json,
    method: String,
    http_port: String,
    /// Mode declaration name. It lowers to the mode component.
    mode_name: String,
    input_expr: Json,
    prefix: String,
    suffix: String,
    exact: String,
    query: String,
    body: Vec<BodyField>,
}

/// Interpret a legacy `program` declaration into the counter Kith scene.
pub fn prepare_program(module: &Json) -> Result<Prepared, Error> {
    let model = model(module)?;
    let http_port = model.http_port.clone();
    let body = model
        .body
        .iter()
        .map(|field| BodyField {
            name: field.name.clone(),
            type_name: field.type_name.clone(),
        })
        .collect();
    Ok(Prepared {
        program: program(&model)?,
        http_port,
        body,
        kind: PreparedKind::Counter,
        mode_component: model.mode_name.clone(),
    })
}

fn outside(reason: &str) -> Error {
    Error::new(format!("{OUTSIDE}: {reason}"))
}

fn model(module: &Json) -> Result<Model, Error> {
    let programs = of_kind(module, "program");
    let [program] = programs.as_slice() else {
        return Err(outside("the module does not declare exactly one program"));
    };
    let selections = array(program, "selections");
    let [selection] = selections else {
        return Err(outside("the program does not select exactly one mode"));
    };
    let mode_name = segments(selection.get("mode").unwrap_or(&Json::Null));
    let Some(mode) = declaration(module, &mode_name) else {
        return Err(outside("the selected mode is missing"));
    };
    if kind(mode) != Some("mode") || text(mode, "modeKind") != Some("Web") {
        return Err(outside("the selected mode is not Web"));
    }
    let Some(mode_component) = text(mode, "name").map(str::to_string) else {
        return Err(outside("the selected mode has no name"));
    };
    let controllers = section(mode, "controllers")?;
    let [binding] = controllers else {
        return Err(outside("the mode does not reach exactly one controller"));
    };
    let component_path = segments(binding.get("component").unwrap_or(&Json::Null));
    let [context_name, member_name] = component_path.as_slice() else {
        return Err(outside("the controller is not a context member"));
    };
    let http_port = text(binding, "name").unwrap_or("http").to_string();
    let Some(context) = find(module, "context", context_name) else {
        return Err(outside("the context is missing"));
    };
    let Some(member) = array(context, "members")
        .iter()
        .find(|member| text(member, "name") == Some(member_name))
    else {
        return Err(outside("the context member is missing"));
    };
    if member.get("exported").and_then(Json::as_bool) != Some(true) {
        return Err(outside("the controller member is not exported"));
    }
    let Some(controller_name) = text(member, "declaration") else {
        return Err(outside("the controller declaration is missing"));
    };
    let Some(controller) = find(module, "controller", controller_name) else {
        return Err(outside("the controller is missing"));
    };
    let routes = array(controller, "routes");
    let [route] = routes else {
        return Err(outside("the controller does not declare exactly one route"));
    };
    if route.get("public").and_then(Json::as_bool) != Some(true) {
        return Err(outside("the route is not public"));
    }
    let shapes = array(route, "requestShapes");
    if shapes
        .iter()
        .any(|shape| matches!(kind(shape), Some("query" | "headers")))
    {
        return Err(outside("the route declares a query or header shape"));
    }
    let Some(body_shape) = shapes.iter().find(|shape| kind(shape) == Some("body")) else {
        return Err(outside("the route does not declare a body"));
    };
    let body = body_fields(body_shape.get("pattern").unwrap_or(&Json::Null))?;
    let operation_path = segments(route.get("operation").unwrap_or(&Json::Null));
    let [parameter, operation_name] = operation_path.as_slice() else {
        return Err(outside("the route operation is not a manager parameter"));
    };
    let Some(manager_name) = parameter_type(controller, parameter) else {
        return Err(outside("the manager parameter is missing"));
    };
    let Some(manager) = find(module, "manager", &manager_name) else {
        return Err(outside("the manager is missing"));
    };
    let operations = array(manager, "operations");
    let [operation] = operations else {
        return Err(outside(
            "the manager does not declare exactly one operation",
        ));
    };
    if text(operation, "name") != Some(operation_name) {
        return Err(outside("the route names a different operation"));
    };
    let port = text(operation, "aggregateParameter")
        .unwrap_or("counter")
        .to_string();
    let Some(aggregate_name) = parameter_type(manager, &port) else {
        return Err(outside("the aggregate parameter is missing"));
    };
    let Some(aggregate) = find(module, "aggregate", &aggregate_name) else {
        return Err(outside("the aggregate is missing"));
    };
    let commands = array(aggregate, "commands");
    let [command] = commands else {
        return Err(outside(
            "the aggregate does not declare exactly one command",
        ));
    };
    let events = array(aggregate, "events");
    let [_event] = events else {
        return Err(outside("the aggregate does not declare exactly one event"));
    };
    let states = array(aggregate, "states");
    let [state] = states else {
        return Err(outside("the aggregate does not declare exactly one state"));
    };
    let Some(state_name) = text(state, "name").map(str::to_string) else {
        return Err(outside("the state has no name"));
    };
    if text(aggregate, "start") != Some(state_name.as_str()) {
        return Err(outside("the only state is not the start state"));
    }
    let handlers = array(state, "handlers");
    let mut command_handler = None;
    let mut event_handler = None;
    for handler in handlers {
        if handler.get("command").is_some() {
            if command_handler.replace(handler).is_some() {
                return Err(outside("the state handles more than one command"));
            }
        } else if handler.get("event").is_some() {
            if event_handler.replace(handler).is_some() {
                return Err(outside("the state handles more than one event"));
            }
        } else {
            return Err(outside("the state has a handler this scene does not lower"));
        }
    }
    let Some(command_handler) = command_handler else {
        return Err(outside("the state does not handle its command"));
    };
    let Some(event_handler) = event_handler else {
        return Err(outside("the state does not handle its event"));
    };
    let decision = command_handler.get("decision").unwrap_or(&Json::Null);
    if kind(decision) != Some("emit") {
        return Err(outside("the command does not emit"));
    }
    let emitted = array(decision, "events");
    let [emitted] = emitted else {
        return Err(outside("the command does not emit exactly one event"));
    };
    if event_handler.get("move").map(Json::is_null) == Some(false)
        && event_handler.get("move").is_some()
        && !event_handler.get("move").unwrap().is_null()
    {
        return Err(outside("the event moves to another state"));
    }
    let Some(method) = text(route, "method").map(str::to_string) else {
        return Err(outside("the route has no method"));
    };
    let Some(path) = text(route, "path") else {
        return Err(outside("the route has no path"));
    };
    let (prefix, _param, suffix) = split_template(path)?;
    let exact = format!("^{}[^/?]+{}$", escape_regex(&prefix), escape_regex(&suffix));
    let query = format!(
        "^{}[^/?]+{}\\?",
        escape_regex(&prefix),
        escape_regex(&suffix)
    );
    let identity = text(aggregate, "identityField").unwrap_or("id").to_string();
    let mut fields = Vec::new();
    for field in array(aggregate, "fields") {
        let Some(name) = text(field, "name") else {
            continue;
        };
        fields.push(DomainField {
            name: name.to_string(),
            initial: field
                .get("initial")
                .cloned()
                .unwrap_or_else(|| json!({"kind": "value", "value": null})),
        });
    }
    let sets = array(event_handler, "set")
        .iter()
        .filter_map(|set| {
            Some((
                text(set, "field")?.to_string(),
                set.get("expression")?.clone(),
            ))
        })
        .collect::<Vec<_>>();
    Ok(Model {
        aggregate: aggregate_name,
        identity,
        fields,
        command: text(command, "name").unwrap_or("Increment").to_string(),
        command_pattern: command
            .get("pattern")
            .cloned()
            .unwrap_or_else(|| json!({"kind": "any"})),
        event: text(emitted, "name").unwrap_or("Incremented").to_string(),
        emit: emitted
            .get("payload")
            .cloned()
            .unwrap_or_else(|| json!({"kind": "value", "value": null})),
        sets,
        state_name,
        port,
        identity_expr: operation
            .get("identity")
            .cloned()
            .unwrap_or_else(|| refer("input")),
        payload_expr: operation
            .get("payload")
            .cloned()
            .unwrap_or_else(|| refer("input")),
        method,
        http_port,
        mode_name: mode_component,
        input_expr: route
            .get("input")
            .cloned()
            .unwrap_or_else(|| json!({"kind": "value", "value": null})),
        prefix,
        suffix,
        exact,
        query,
        body,
    })
}

fn program(model: &Model) -> Result<Program, Error> {
    let mut program = Program {
        kind: "program".into(),
        imports: vec![
            import("kith:http", &["Server"]),
            import("kith:process", &["Process"]),
            import("kith:time", &["Clock"]),
            import("kith:store", &["Store"]),
            import("kith:encoding", &["utf8_decode"]),
        ],
        exports: vec![Export {
            kind: "export".into(),
            name: "Main".into(),
        }],
        decorators: Vec::new(),
        contracts: Vec::new(),
        components: vec![
            application(model),
            mode_component(model),
            controller(model),
            manager(model),
            aggregate(model),
        ],
        scenes: vec![Scene {
            kind: "scene".into(),
            name: "Main".into(),
            parameters: Vec::new(),
            attributes: Vec::new(),
            metadata: Default::default(),
            root: instance(
                "Application",
                None,
                vec![
                    instance("Process", Some("proc"), vec![]),
                    instance(
                        &model.mode_name,
                        Some(&model.mode_name),
                        vec![instance(
                            "CounterHttp",
                            Some(&model.http_port),
                            vec![
                                instance("Server", Some("server"), vec![]),
                                instance(
                                    "CounterManager",
                                    Some("manager"),
                                    vec![instance(
                                        "Counter",
                                        Some(&model.port),
                                        vec![
                                            instance("Store", Some("store"), vec![]),
                                            instance("Clock", Some("clock"), vec![]),
                                        ],
                                    )],
                                ),
                            ],
                        )],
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

fn application(model: &Model) -> Component {
    component(
        "Application",
        vec![
            field("argv", None),
            field("env", None),
            field("argvReady", Some(bool_lit(false))),
            field("envReady", Some(bool_lit(false))),
        ],
        vec![
            port("proc", "Process"),
            port(&model.mode_name, &model.mode_name),
        ],
        vec![
            state(
                "Start",
                true,
                vec![handler(
                    &["init"],
                    json!({"kind": "any"}),
                    vec![
                        send_to("proc", seq(vec![sym("Argv")])),
                        send_to(
                            "proc",
                            seq(vec![
                                sym("Env"),
                                arr(vec![str_lit("MODE"), str_lit("HOST_NAME"), str_lit("PORT")]),
                            ]),
                        ),
                        goto("Wait"),
                    ],
                )],
            ),
            state(
                "Wait",
                false,
                vec![
                    handler(
                        &["up"],
                        p_then(vec![p_sym("Argv"), p_var("argv", "any")]),
                        vec![
                            assign("argv", refer("argv")),
                            assign("argvReady", bool_lit(true)),
                            send_self(seq(vec![
                                str_lit("Check"),
                                refer("argvReady"),
                                refer("envReady"),
                            ])),
                        ],
                    ),
                    handler(
                        &["up"],
                        p_then(vec![p_sym("Env"), p_var("env", "any")]),
                        vec![
                            assign("env", refer("env")),
                            assign("envReady", bool_lit(true)),
                            send_self(seq(vec![
                                str_lit("Check"),
                                refer("argvReady"),
                                refer("envReady"),
                            ])),
                        ],
                    ),
                    handler(
                        &["self"],
                        p_then(vec![
                            p_eq(json!("Check")),
                            p_eq(json!(true)),
                            p_eq(json!(true)),
                        ]),
                        vec![goto("Config")],
                    ),
                    handler(
                        &["self"],
                        p_then(vec![
                            p_eq(json!("Check")),
                            p_var("left", "any"),
                            p_var("right", "any"),
                        ]),
                        vec![],
                    ),
                ],
            ),
            state(
                "Config",
                false,
                vec![
                    handler(
                        &["down"],
                        p_then(vec![
                            p_eq(json!("Selected")),
                            p_var("host", "string"),
                            p_var("port", "number"),
                        ]),
                        vec![
                            send_to(
                                &model.mode_name,
                                seq(vec![str_lit("Listen"), refer("host"), refer("port")]),
                            ),
                            goto("Running"),
                        ],
                    ),
                    handler(
                        &["down"],
                        p_then(vec![p_eq(json!("Invalid")), p_var("message", "string")]),
                        vec![
                            expr(call("print", vec![refer("message")])),
                            send_to("proc", seq(vec![sym("Exit"), num(2.0)])),
                            goto("Stopped"),
                        ],
                    ),
                ],
            ),
            state("Running", false, vec![]),
            state("Stopped", false, vec![]),
        ],
    )
}

/// The selected mode is a component. It starts the controller it holds.
fn mode_component(model: &Model) -> Component {
    component(
        &model.mode_name,
        Vec::new(),
        vec![port(&model.http_port, "CounterHttp")],
        vec![
            state(
                "Idle",
                true,
                vec![handler(
                    &["down"],
                    p_then(vec![
                        p_eq(json!("Listen")),
                        p_var("host", "string"),
                        p_var("port", "number"),
                    ]),
                    vec![
                        send_to(
                            &model.http_port,
                            seq(vec![str_lit("Listen"), refer("host"), refer("port")]),
                        ),
                        goto("Running"),
                    ],
                )],
            ),
            state("Running", false, vec![]),
        ],
    )
}

fn controller(model: &Model) -> Component {
    let json_type = json_type_pattern();
    component(
        "CounterHttp",
        vec![
            field("requestId", None),
            field("path", None),
            field("requestHeaders", None),
            field("contentType", None),
            field("chunks", Some(str_lit(""))),
            field("bodyText", None),
            field("decoding", Some(bool_lit(false))),
            field("pullAgain", Some(bool_lit(false))),
            field("needPull", Some(bool_lit(false))),
            field("pulls", Some(num(0.0))),
            field("pathId", None),
            field("input", None),
            field("status", None),
            field("response", None),
            field("responseHeaders", None),
        ]
        .into_iter()
        .chain(model.body.iter().map(|field| field_named(&field.name)))
        .collect(),
        vec![port("server", "Server"), port("manager", "CounterManager")],
        vec![
            state(
                "Idle",
                true,
                vec![handler(
                    &["down"],
                    p_then(vec![
                        p_eq(json!("Listen")),
                        p_var("host", "string"),
                        p_var("port", "number"),
                    ]),
                    vec![
                        send_to(
                            "server",
                            seq(vec![sym("Listen"), refer("host"), refer("port")]),
                        ),
                        goto("Binding"),
                    ],
                )],
            ),
            state(
                "Binding",
                false,
                vec![
                    handler(
                        &["up"],
                        p_then(vec![
                            p_sym("Listening"),
                            p_var("host", "string"),
                            p_var("port", "number"),
                        ]),
                        vec![
                            expr(call(
                                "print",
                                vec![call(
                                    "format",
                                    vec![
                                        str_lit("Server running at http://{0}:{1}/\n"),
                                        refer("host"),
                                        refer("port"),
                                    ],
                                )],
                            )),
                            goto("Serving"),
                        ],
                    ),
                    handler(
                        &["up"],
                        p_then(vec![p_sym("Error"), p_var("reason", "any")]),
                        vec![
                            expr(call("print", vec![str_lit("Server failed to listen\n")])),
                            goto("Idle"),
                        ],
                    ),
                ],
            ),
            state(
                "Serving",
                false,
                vec![handler(
                    &["up"],
                    p_then(vec![
                        p_sym("Request"),
                        p_var("requestId", "string"),
                        p_var("method", "string"),
                        p_var("path", "string"),
                        p_var("headers", "any"),
                    ]),
                    vec![
                        assign("requestId", refer("requestId")),
                        assign("path", refer("path")),
                        assign("requestHeaders", refer("headers")),
                        assign(
                            "contentType",
                            call(
                                "coalesce",
                                vec![
                                    member("Content-Type", refer("requestHeaders")),
                                    member("content-type", refer("requestHeaders")),
                                    member("CONTENT-TYPE", refer("requestHeaders")),
                                    str_lit(""),
                                ],
                            ),
                        ),
                        assign("chunks", str_lit("")),
                        assign("decoding", bool_lit(false)),
                        send_self(seq(vec![
                            str_lit("Route"),
                            refer("requestId"),
                            refer("method"),
                            refer("path"),
                            refer("contentType"),
                        ])),
                        goto("Routing"),
                    ],
                )],
            ),
            state(
                "Routing",
                false,
                vec![
                    handler(
                        &["self"],
                        p_then(vec![
                            p_eq(json!("Route")),
                            p_var("requestId", "string"),
                            p_eq(json!(model.method.clone())),
                            p_var_pat("path", p_re(&model.exact)),
                            p_var_pat("contentType", p_re(&json_type)),
                        ]),
                        vec![
                            assign("pulls", num(0.0)),
                            assign("pullAgain", bool_lit(false)),
                            send_to("server", seq(vec![sym("Pull"), refer("requestId")])),
                            goto("Reading"),
                        ],
                    ),
                    handler(
                        &["self"],
                        p_then(vec![
                            p_eq(json!("Route")),
                            p_var("requestId", "string"),
                            p_eq(json!(model.method.clone())),
                            p_var_pat("path", p_re(&model.exact)),
                            p_var("contentType", "any"),
                        ]),
                        problem(415.0, "Unsupported Media Type", None),
                    ),
                    handler(
                        &["self"],
                        p_then(vec![
                            p_eq(json!("Route")),
                            p_var("requestId", "string"),
                            p_var("method", "string"),
                            p_var_pat("path", p_re(&model.exact)),
                            p_var("contentType", "any"),
                        ]),
                        problem(405.0, "Method Not Allowed", Some(model.method.as_str())),
                    ),
                    handler(
                        &["self"],
                        p_then(vec![
                            p_eq(json!("Route")),
                            p_var("requestId", "string"),
                            p_var("method", "string"),
                            p_var_pat("path", p_re(&model.query)),
                            p_var("contentType", "any"),
                        ]),
                        problem(400.0, "Bad Request", None),
                    ),
                    handler(
                        &["self"],
                        p_then(vec![
                            p_eq(json!("Route")),
                            p_var("requestId", "string"),
                            p_var("method", "any"),
                            p_var("path", "any"),
                            p_var("contentType", "any"),
                        ]),
                        problem(404.0, "Not Found", None),
                    ),
                ],
            ),
            state(
                "Reading",
                false,
                vec![
                    handler(
                        &["up"],
                        p_then(vec![
                            p_sym("Chunk"),
                            p_var("id", "string"),
                            p_var("bytes", "any"),
                        ]),
                        vec![
                            assign(
                                "chunks",
                                call(
                                    "format",
                                    vec![
                                        str_lit("{0}{1}"),
                                        refer("chunks"),
                                        call("utf8_decode", vec![refer("bytes")]),
                                    ],
                                ),
                            ),
                            assign("needPull", bool_lit(true)),
                        ],
                    ),
                    handler(
                        &["up"],
                        p_then(vec![p_sym("End"), p_var("id", "string")]),
                        vec![
                            assign("bodyText", refer("chunks")),
                            assign("decoding", bool_lit(true)),
                            goto("Decode"),
                        ],
                    ),
                    handler(
                        &["up"],
                        p_then(vec![
                            p_sym("Error"),
                            p_var("id", "any"),
                            p_var("reason", "any"),
                        ]),
                        vec![
                            assign("pulls", call("add", vec![refer("pulls"), num(1.0)])),
                            assign("pullAgain", bool_lit(true)),
                        ],
                    ),
                    handler(
                        &["down"],
                        p_then(vec![p_eq(json!("Pull"))]),
                        vec![
                            assign("pullAgain", bool_lit(false)),
                            assign("needPull", bool_lit(false)),
                            send_to("server", seq(vec![sym("Pull"), refer("requestId")])),
                        ],
                    ),
                    handler(
                        &["down"],
                        p_then(vec![p_eq(json!("Complete"))]),
                        vec![
                            assign("pullAgain", bool_lit(false)),
                            assign("needPull", bool_lit(false)),
                            assign("bodyText", refer("chunks")),
                            assign("decoding", bool_lit(true)),
                            goto("Decode"),
                        ],
                    ),
                    handler(
                        &["down"],
                        p_then(vec![p_eq(json!("GiveUp"))]),
                        problem(400.0, "Bad Request", None),
                    ),
                ],
            ),
            state(
                "Decode",
                false,
                vec![
                    handler(
                        &["down"],
                        p_then(vec![p_eq(json!("Body")), p_var("body", "any")]),
                        decode_body(model),
                    ),
                    handler(&["down"], p_then(vec![p_eq(json!("BodyInvalid"))]), {
                        let mut steps = vec![assign("decoding", bool_lit(false))];
                        steps.extend(problem(400.0, "Bad Request", None));
                        steps
                    }),
                ],
            ),
            state(
                "Working",
                false,
                vec![
                    handler(
                        &["up"],
                        p_then(vec![
                            p_eq(json!("Accepted")),
                            p_var("events", "any"),
                            p_var("version", "any"),
                        ]),
                        reply(
                            200.0,
                            "application/json",
                            obj(vec![
                                ("kind", str_lit("accepted")),
                                ("events", refer("events")),
                                ("version", refer("version")),
                            ]),
                            None,
                        ),
                    ),
                    handler(
                        &["up"],
                        p_then(vec![p_eq(json!("Rejected")), p_var("reason", "any")]),
                        reply(
                            422.0,
                            "application/json",
                            obj(vec![
                                ("kind", str_lit("rejected")),
                                ("reason", refer("reason")),
                            ]),
                            None,
                        ),
                    ),
                    handler(
                        &["up"],
                        p_then(vec![p_eq(json!("Conflicted"))]),
                        reply(
                            409.0,
                            "application/json",
                            obj(vec![("kind", str_lit("conflicted"))]),
                            None,
                        ),
                    ),
                    handler(
                        &["up"],
                        p_then(vec![
                            p_eq(json!("Failed")),
                            p_var("error", "any"),
                            p_var("mayHaveCommitted", "any"),
                        ]),
                        problem(500.0, "Internal Server Error", None),
                    ),
                ],
            ),
            state(
                "Reply",
                false,
                vec![handler(
                    &["self"],
                    p_eq(json!("Reply")),
                    vec![
                        send_to(
                            "server",
                            seq(vec![
                                sym("Status"),
                                refer("requestId"),
                                refer("status"),
                                refer("responseHeaders"),
                            ]),
                        ),
                        send_to(
                            "server",
                            seq(vec![sym("Push"), refer("requestId"), refer("response")]),
                        ),
                        goto("Pushing"),
                    ],
                )],
            ),
            state(
                "Pushing",
                false,
                vec![
                    handler(
                        &["up"],
                        p_then(vec![p_sym("Pushed"), p_var("id", "string")]),
                        vec![
                            send_to("server", seq(vec![sym("BodyEnd"), refer("requestId")])),
                            goto("Closing"),
                        ],
                    ),
                    handler(
                        &["up"],
                        p_then(vec![
                            p_sym("Error"),
                            p_var("id", "any"),
                            p_var("reason", "any"),
                        ]),
                        vec![goto("Serving")],
                    ),
                ],
            ),
            state(
                "Closing",
                false,
                vec![
                    handler(
                        &["up"],
                        p_then(vec![p_sym("Responded"), p_var("id", "string")]),
                        vec![goto("Serving")],
                    ),
                    handler(
                        &["up"],
                        p_then(vec![
                            p_sym("Error"),
                            p_var("id", "any"),
                            p_var("reason", "any"),
                        ]),
                        vec![goto("Serving")],
                    ),
                ],
            ),
        ],
    )
}

fn decode_body(model: &Model) -> Vec<Statement> {
    let mut steps = vec![
        assign("decoding", bool_lit(false)),
        assign("pathId", slice_path(&model.prefix, &model.suffix)),
    ];
    for field in &model.body {
        steps.push(assign(&field.name, member(&field.name, refer("body"))));
    }
    steps.push(assign("input", rewrite(&model.input_expr)));
    steps.push(send_to(
        "manager",
        seq(vec![str_lit(&model.command), refer("input")]),
    ));
    steps.push(goto("Working"));
    steps
}

fn slice_path(prefix: &str, suffix: &str) -> Json {
    let end = if suffix.is_empty() {
        call("length", vec![refer("path")])
    } else {
        call(
            "sub",
            vec![
                call("length", vec![refer("path")]),
                num(suffix.len() as f64),
            ],
        )
    };
    call("slice", vec![refer("path"), num(prefix.len() as f64), end])
}

fn manager(model: &Model) -> Component {
    component(
        "CounterManager",
        vec![
            field("input", None),
            field("events", None),
            field("version", None),
            field("reason", None),
            field("error", None),
        ],
        vec![port(&model.port, "Counter")],
        vec![
            state(
                "Idle",
                true,
                vec![handler(
                    &["down"],
                    p_then(vec![
                        p_eq(json!(model.command.clone())),
                        p_var("input", "any"),
                    ]),
                    vec![
                        assign("input", refer("input")),
                        send_to(
                            &model.port,
                            seq(vec![
                                str_lit(&model.command),
                                model.identity_expr.clone(),
                                model.payload_expr.clone(),
                            ]),
                        ),
                        goto("Working"),
                    ],
                )],
            ),
            state(
                "Working",
                false,
                vec![
                    handler(
                        &["up"],
                        p_then(vec![
                            p_eq(json!("Accepted")),
                            p_var("events", "any"),
                            p_var("version", "any"),
                        ]),
                        vec![
                            send_up(seq(vec![
                                str_lit("Accepted"),
                                refer("events"),
                                refer("version"),
                            ])),
                            goto("Idle"),
                        ],
                    ),
                    handler(
                        &["up"],
                        p_then(vec![p_eq(json!("Rejected")), p_var("reason", "any")]),
                        vec![
                            send_up(seq(vec![str_lit("Rejected"), refer("reason")])),
                            goto("Idle"),
                        ],
                    ),
                    handler(
                        &["up"],
                        p_then(vec![p_eq(json!("Conflicted"))]),
                        vec![send_up(seq(vec![str_lit("Conflicted")])), goto("Idle")],
                    ),
                    handler(
                        &["up"],
                        p_then(vec![
                            p_eq(json!("Failed")),
                            p_var("error", "any"),
                            p_var("mayHaveCommitted", "any"),
                        ]),
                        vec![
                            send_up(seq(vec![
                                str_lit("Failed"),
                                refer("error"),
                                refer("mayHaveCommitted"),
                            ])),
                            goto("Idle"),
                        ],
                    ),
                ],
            ),
        ],
    )
}

fn aggregate(model: &Model) -> Component {
    let mut fields = vec![
        field("storeKey", None),
        field("commandId", None),
        field("version", None),
        field("recordedAt", None),
        field("attempts", Some(num(0.0))),
        field("payload", None),
        field("input", None),
        field("emitted", None),
        field("events", None),
        field("error", None),
        field("reason", None),
    ];
    for domain in &model.fields {
        fields.push(field(&domain.name, Some(domain.initial.clone())));
    }
    let mut missing = vec![assign("version", null_lit())];
    let mut loaded = vec![assign("version", refer("version"))];
    for domain in &model.fields {
        if domain.name == model.identity {
            missing.push(assign(&domain.name, refer("commandId")));
            loaded.push(assign(&domain.name, refer("commandId")));
        } else {
            missing.push(assign(&domain.name, domain.initial.clone()));
            loaded.push(assign(&domain.name, member(&domain.name, refer("value"))));
        }
    }
    missing.extend([send_to("clock", str_lit("Now")), goto("Timing")]);
    loaded.extend([send_to("clock", str_lit("Now")), goto("Timing")]);

    let mut decide = vec![
        assign("input", refer("payload")),
        assign("emitted", rewrite(&model.emit)),
        assign(
            "events",
            arr(vec![obj(vec![
                ("name", str_lit(&model.event)),
                ("payload", refer("emitted")),
            ])]),
        ),
        assign("input", refer("emitted")),
    ];
    for (name, expression) in &model.sets {
        decide.push(assign(name, rewrite(expression)));
    }
    let mut document = vec![
        ("state", str_lit(&model.state_name)),
        ("recordedAt", refer("recordedAt")),
    ];
    for domain in &model.fields {
        document.push((domain.name.as_str(), refer(&domain.name)));
    }
    decide.extend([
        send_to(
            "store",
            seq(vec![
                str_lit("Save"),
                refer("storeKey"),
                refer("version"),
                obj(document),
            ]),
        ),
        goto("Saving"),
    ]);

    component(
        "Counter",
        fields,
        vec![port("store", "Store"), port("clock", "Clock")],
        vec![
            state(
                "Idle",
                true,
                vec![handler(
                    &["down"],
                    p_then(vec![
                        p_eq(json!(model.command.clone())),
                        p_var("identity", "string"),
                        p_var("payload", "any"),
                    ]),
                    vec![
                        assign("payload", refer("payload")),
                        assign("commandId", refer("identity")),
                        assign("attempts", num(1.0)),
                        assign(
                            "storeKey",
                            call(
                                "format",
                                vec![
                                    str_lit("{0}{1}"),
                                    str_lit(&format!("{}:", model.aggregate)),
                                    refer("commandId"),
                                ],
                            ),
                        ),
                        send_to("store", seq(vec![str_lit("Load"), refer("storeKey")])),
                        goto("Loading"),
                    ],
                )],
            ),
            state(
                "Loading",
                false,
                vec![
                    handler(
                        &["up"],
                        p_then(vec![p_eq(json!("Missing")), p_var("key", "string")]),
                        missing,
                    ),
                    handler(
                        &["up"],
                        p_then(vec![
                            p_eq(json!("Document")),
                            p_var("key", "string"),
                            p_var("version", "number"),
                            p_var("value", "any"),
                        ]),
                        loaded,
                    ),
                    handler(
                        &["up"],
                        p_then(vec![p_eq(json!("Error")), p_var("error", "string")]),
                        failed(false),
                    ),
                ],
            ),
            state(
                "Timing",
                false,
                vec![
                    handler(
                        &["up"],
                        p_then(vec![p_eq(json!("Instant")), p_var("recordedAt", "any")]),
                        vec![
                            assign("recordedAt", refer("recordedAt")),
                            send_self(refer("payload")),
                            goto("Deciding"),
                        ],
                    ),
                    handler(
                        &["up"],
                        p_then(vec![p_eq(json!("Error")), p_var("error", "string")]),
                        failed(false),
                    ),
                ],
            ),
            state(
                "Deciding",
                false,
                vec![
                    handler(&["self"], model.command_pattern.clone(), decide),
                    handler(
                        &["self"],
                        p_any(),
                        vec![
                            send_up(seq(vec![
                                str_lit("Rejected"),
                                str_lit(&format!("input does not match {}", model.command)),
                            ])),
                            goto("Idle"),
                        ],
                    ),
                ],
            ),
            state(
                "Saving",
                false,
                vec![
                    handler(
                        &["up"],
                        p_then(vec![
                            p_eq(json!("Saved")),
                            p_var("key", "string"),
                            p_var("version", "number"),
                        ]),
                        vec![
                            send_up(seq(vec![
                                str_lit("Accepted"),
                                refer("events"),
                                refer("version"),
                            ])),
                            goto("Idle"),
                        ],
                    ),
                    handler(
                        &["up"],
                        p_then(vec![
                            p_eq(json!("Conflict")),
                            p_var("key", "string"),
                            p_var("version", "any"),
                        ]),
                        vec![
                            send_self(seq(vec![str_lit("Again"), refer("attempts")])),
                            goto("Again"),
                        ],
                    ),
                    handler(
                        &["up"],
                        p_then(vec![p_eq(json!("Error")), p_var("error", "string")]),
                        failed(false),
                    ),
                ],
            ),
            state(
                "Again",
                false,
                vec![
                    handler(
                        &["self"],
                        p_then(vec![p_eq(json!("Again")), p_eq(json!(1))]),
                        vec![
                            assign("attempts", num(2.0)),
                            send_to("store", seq(vec![str_lit("Load"), refer("storeKey")])),
                            goto("Loading"),
                        ],
                    ),
                    handler(
                        &["self"],
                        p_then(vec![p_eq(json!("Again")), p_eq(json!(2))]),
                        vec![
                            assign("attempts", num(3.0)),
                            send_to("store", seq(vec![str_lit("Load"), refer("storeKey")])),
                            goto("Loading"),
                        ],
                    ),
                    handler(
                        &["self"],
                        p_then(vec![p_eq(json!("Again")), p_eq(json!(3))]),
                        vec![send_up(seq(vec![str_lit("Conflicted")])), goto("Idle")],
                    ),
                ],
            ),
        ],
    )
}

fn failed(may_have_committed: bool) -> Vec<Statement> {
    vec![
        send_up(seq(vec![
            str_lit("Failed"),
            refer("error"),
            bool_lit(may_have_committed),
        ])),
        goto("Idle"),
    ]
}

fn problem(status: f64, title: &str, allow: Option<&str>) -> Vec<Statement> {
    reply(
        status,
        "application/problem+json",
        obj(vec![("status", num(status)), ("title", str_lit(title))]),
        allow,
    )
}

fn reply(status: f64, media: &str, body: Json, allow: Option<&str>) -> Vec<Statement> {
    let headers = match allow {
        Some(value) => obj(vec![
            ("Content-Type", str_lit(media)),
            ("Allow", str_lit(value)),
        ]),
        None => obj(vec![("Content-Type", str_lit(media))]),
    };
    vec![
        assign("status", num(status)),
        assign("response", call("json", vec![body])),
        assign("responseHeaders", headers),
        send_self(str_lit("Reply")),
        goto("Reply"),
    ]
}

fn rewrite(expression: &Json) -> Json {
    if let Some(name) = state_field(expression) {
        return refer(name);
    }
    if request_member(expression, "path").is_some() {
        return refer("pathId");
    }
    if let Some(name) = request_member(expression, "body") {
        return refer(name);
    }
    match expression {
        Json::Array(items) => Json::Array(items.iter().map(rewrite).collect()),
        Json::Object(map) => {
            let mut out = serde_json::Map::new();
            for (key, value) in map {
                out.insert(key.clone(), rewrite(value));
            }
            Json::Object(out)
        }
        other => other.clone(),
    }
}

fn state_field(expression: &Json) -> Option<&str> {
    let (name, parent) = member_of(expression)?;
    let ("fields", state) = member_of(parent)? else {
        return None;
    };
    if kind(state) == Some("reference") && text(state, "name") == Some("state") {
        Some(name)
    } else {
        None
    }
}

fn request_member<'a>(expression: &'a Json, middle: &str) -> Option<&'a str> {
    let (name, parent) = member_of(expression)?;
    let (found, request) = member_of(parent)?;
    if found == middle
        && kind(request) == Some("reference")
        && text(request, "name") == Some("request")
    {
        Some(name)
    } else {
        None
    }
}

fn member_of(expression: &Json) -> Option<(&str, &Json)> {
    if kind(expression) != Some("member") {
        return None;
    }
    Some((text(expression, "name")?, expression.get("expression")?))
}

fn body_fields(pattern: &Json) -> Result<Vec<BodyField>, Error> {
    let Some(keys) = object_keys(pattern) else {
        return Err(outside("the body pattern is not an object"));
    };
    if keys.is_empty() {
        return Err(outside("the body pattern has no fields"));
    }
    let mut fields = Vec::new();
    for (name, pattern) in keys {
        let Some(type_name) = pattern_type(&pattern) else {
            return Err(outside(&format!(
                "a body field is not a string or number: {pattern}"
            )));
        };
        fields.push(BodyField { name, type_name });
    }
    Ok(fields)
}

fn object_keys(pattern: &Json) -> Option<Vec<(String, Json)>> {
    match kind(pattern)? {
        "group" | "into" => object_keys(pattern.get("pattern")?),
        "and" => {
            for child in pattern.get("patterns")?.as_array()? {
                if let Some(keys) = object_keys(child) {
                    return Some(keys);
                }
            }
            None
        }
        "over" => {
            let keys = pattern.get("keys")?;
            let map = keys.as_object()?;
            Some(
                map.iter()
                    .map(|(name, pattern)| (name.clone(), pattern.clone()))
                    .collect(),
            )
        }
        _ => None,
    }
}

fn pattern_type(pattern: &Json) -> Option<String> {
    match kind(pattern)? {
        "type" => {
            let name = text(pattern, "type")?;
            matches!(name, "string" | "number").then(|| name.to_string())
        }
        "variable" | "group" | "into" => pattern_type(pattern.get("pattern")?),
        _ => None,
    }
}

fn split_template(path: &str) -> Result<(String, String, String), Error> {
    let Some(start) = path.find('{') else {
        return Err(outside("the route path has no parameter"));
    };
    let Some(end) = path[start + 1..].find('}').map(|index| index + start + 1) else {
        return Err(outside("the route path parameter is not closed"));
    };
    if path[end + 1..].contains('{') {
        return Err(outside("the route path has more than one parameter"));
    }
    let param = &path[start + 1..end];
    if param.is_empty() {
        return Err(outside("the route path parameter is empty"));
    }
    Ok((
        path[..start].to_string(),
        param.to_string(),
        path[end + 1..].to_string(),
    ))
}

fn json_type_pattern() -> String {
    fn fold(text: &str) -> String {
        text.chars()
            .map(|char| {
                let lower = char.to_ascii_lowercase();
                let upper = char.to_ascii_uppercase();
                if lower != upper {
                    format!("[{upper}{lower}]")
                } else {
                    escape_regex(&char.to_string())
                }
            })
            .collect()
    }
    format!("^{}/{}($|;)", fold("application"), fold("json"))
}

fn escape_regex(text: &str) -> String {
    let mut out = String::new();
    for char in text.chars() {
        if ".+*?()[]{}|^$\\".contains(char) {
            out.push('\\');
        }
        out.push(char);
    }
    out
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
        return Err(outside("the mode has no controller section"));
    };
    Ok(array(found, "bindings"))
}

fn parameter_type(declaration: &Json, name: &str) -> Option<String> {
    array(declaration, "parameters")
        .iter()
        .find(|parameter| text(parameter, "name") == Some(name))
        .and_then(|parameter| text(parameter, "type"))
        .map(str::to_string)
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

pub(crate) fn import(module_url: &str, names: &[&str]) -> Import {
    Import {
        kind: "import".into(),
        module_url: module_url.into(),
        names: names.iter().map(|name| (*name).to_string()).collect(),
    }
}

pub(crate) fn component(
    name: &str,
    fields: Vec<Field>,
    ports: Vec<Port>,
    states: Vec<State>,
) -> Component {
    Component {
        kind: "component".into(),
        name: name.into(),
        fulfills: Vec::new(),
        fields,
        ports,
        states,
        attributes: Vec::new(),
        metadata: Default::default(),
    }
}

pub(crate) fn field(name: &str, init: Option<Json>) -> Field {
    Field {
        kind: "field".into(),
        name: name.into(),
        pattern: Some(json!({"kind": "any"})),
        init,
        rules: None,
    }
}

fn field_named(name: &str) -> Field {
    field(name, None)
}

pub(crate) fn port(name: &str, component: &str) -> Port {
    Port {
        kind: "port".into(),
        name: name.into(),
        component: component.into(),
    }
}

pub(crate) fn state(name: &str, start: bool, handlers: Vec<Handler>) -> State {
    State {
        kind: "state".into(),
        name: name.into(),
        start,
        named: true,
        handlers,
    }
}

pub(crate) fn handler(route: &[&str], pattern: Json, body: Vec<Statement>) -> Handler {
    Handler {
        kind: "handler".into(),
        pattern,
        item: None,
        route: route.iter().map(|name| (*name).to_string()).collect(),
        body,
    }
}

pub(crate) fn instance(component: &str, key: Option<&str>, children: Vec<Instance>) -> Instance {
    Instance {
        kind: "instance".into(),
        component: component.into(),
        name: None,
        key: key.map(str::to_string),
        args: Vec::<ConstructArg>::new(),
        children,
        binding: None,
    }
}

pub(crate) fn assign(field: &str, expression: Json) -> Statement {
    Statement::Assign {
        field: field.into(),
        expression,
    }
}

pub(crate) fn send_up(message: Json) -> Statement {
    Statement::SendUp {
        message,
        after: None,
    }
}

pub(crate) fn send_to(port: &str, message: Json) -> Statement {
    Statement::SendTo {
        port: port.into(),
        message,
        after: None,
    }
}

pub(crate) fn send_self(message: Json) -> Statement {
    Statement::Send {
        message,
        after: None,
    }
}

pub(crate) fn expr(expression: Json) -> Statement {
    Statement::Expr { expression }
}

pub(crate) fn goto(state: &str) -> Statement {
    Statement::Goto {
        state: state.into(),
    }
}

pub(crate) fn sym(name: &str) -> Json {
    json!({"kind": "symbol", "name": name})
}

pub(crate) fn str_lit(value: &str) -> Json {
    json!({"kind": "string", "values": [value]})
}

pub(crate) fn num(value: f64) -> Json {
    json!({"kind": "number", "value": value})
}

pub(crate) fn bool_lit(value: bool) -> Json {
    json!({"kind": "boolean", "value": value})
}

fn null_lit() -> Json {
    json!({"kind": "value", "value": null})
}

fn refer(name: &str) -> Json {
    json!({"kind": "reference", "name": name})
}

fn member(name: &str, expression: Json) -> Json {
    json!({"kind": "member", "name": name, "expression": expression})
}

pub(crate) fn call(name: &str, args: Vec<Json>) -> Json {
    json!({
        "kind": "invocation",
        "expression": {"kind": "reference", "name": name},
        "args": args
    })
}

pub(crate) fn seq(items: Vec<Json>) -> Json {
    json!({"kind": "sequence", "items": items})
}

fn obj(keys: Vec<(&str, Json)>) -> Json {
    json!({
        "kind": "object",
        "keys": keys
            .into_iter()
            .map(|(name, expression)| json!({"kind": "objectKey", "name": name, "expression": expression}))
            .collect::<Vec<_>>()
    })
}

fn arr(items: Vec<Json>) -> Json {
    json!({
        "kind": "array",
        "expressions": items
            .into_iter()
            .map(|expression| json!({"kind": "arrayElement", "expression": expression}))
            .collect::<Vec<_>>()
    })
}

pub(crate) fn p_then(patterns: Vec<Json>) -> Json {
    json!({"kind": "then", "patterns": patterns})
}

pub(crate) fn p_eq(value: Json) -> Json {
    json!({"kind": "equal", "value": {"kind": "value.literal", "value": value}})
}

pub(crate) fn p_var(name: &str, type_name: &str) -> Json {
    let pattern = if type_name == "any" {
        json!({"kind": "any"})
    } else {
        json!({"kind": "type", "type": type_name})
    };
    p_var_pat(name, pattern)
}

fn p_var_pat(name: &str, pattern: Json) -> Json {
    json!({"kind": "variable", "name": name, "pattern": pattern})
}

pub(crate) fn p_sym(name: &str) -> Json {
    json!({"kind": "symbol", "name": name})
}

fn p_re(source: &str) -> Json {
    json!({"kind": "regexp", "pattern": source})
}

pub(crate) fn p_any() -> Json {
    json!({"kind": "any"})
}
