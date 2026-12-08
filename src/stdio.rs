//! Coleslaw's ambient Stdio service: contract surface as a Kith component.
//!
//! One component with stdin, stdout, and stderr ports. Jobs send messages such
//! as `@Log`, `@Write`, `@Err`, and `@ReadLine`. Newline, stream choice, and
//! read-line behavior live here — not in the Coleslaw→Kith interpreter.

use crate::error::Error;
use crate::lower::{
    call, component, handler, import, instance, p_eq, p_then, p_var, port, send_to, send_up, seq,
    state, str_lit,
};
use kith_runtime::ast::{Component, Import, Instance, Program, Statement};
use kith_runtime::builtin;
use serde_json::json;

pub const KIND: &str = "Stdio";

/// Imports the stream edges and helpers Stdio's live component needs.
pub fn imports() -> Vec<Import> {
    vec![
        import("kith:stdio", &["Stdin", "Stdout", "Stderr"]),
        import("kith:encoding", &["utf8_encode"]),
        import("kith:data", &["bytes_concat"]),
    ]
}

/// Scene child: `Stdio` with stdin / stdout / stderr ports filled.
pub fn child(key: &str) -> Instance {
    instance(
        KIND,
        Some(key),
        vec![
            instance("Stdin", Some("stdin"), vec![]),
            instance("Stdout", Some("stdout"), vec![]),
            instance("Stderr", Some("stderr"), vec![]),
        ],
    )
}

/// Bind Kith stream / encoding / data exports Stdio uses under the hood.
pub fn bind(program: &mut Program) -> Result<(), Error> {
    for import in imports() {
        builtin::bind(program, &import.module_url, &import.names)
            .map_err(|error| Error::new(error.to_string()))?;
    }
    Ok(())
}

/// Live Stdio component. `@Log` / `@Err` append a newline; `@Write` does not.
pub fn component_decl() -> Component {
    component(
        KIND,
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
                    vec![push("stdout", true)],
                ),
                handler(
                    &["down"],
                    p_then(vec![p_eq(json!("Write")), p_var("text", "string")]),
                    vec![push("stdout", false)],
                ),
                handler(
                    &["down"],
                    p_then(vec![p_eq(json!("Err")), p_var("text", "string")]),
                    vec![push("stderr", true)],
                ),
                handler(
                    &["down"],
                    p_eq(json!("ReadLine")),
                    vec![send_to("stdin", seq(vec![str_lit("Pull")]))],
                ),
                handler(
                    &["up"],
                    p_eq(json!("Pushed")),
                    vec![send_up(str_lit("Pushed"))],
                ),
                handler(
                    &["up"],
                    p_then(vec![p_eq(json!("Error")), p_var("reason", "any")]),
                    vec![send_up(seq(vec![
                        str_lit("Error"),
                        json!({"kind": "reference", "name": "reason"}),
                    ]))],
                ),
            ],
        )],
    )
}

fn push(port: &str, append_newline: bool) -> Statement {
    let text = json!({"kind": "reference", "name": "text"});
    let encoded = call("utf8_encode", vec![text]);
    let payload = if append_newline {
        call(
            "bytes_concat",
            vec![encoded, call("utf8_encode", vec![str_lit("\n")])],
        )
    } else {
        encoded
    };
    send_to(port, seq(vec![str_lit("Push"), payload]))
}
