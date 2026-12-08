//! Native Example service. This is not Coleslaw.
//!
//! `examples/service/app.clsw` only imports it:
//!
//! ```text
//! import "./example.cslw" ExampleService ExampleContract ExampleMock;
//! ```
//!
//! The app runtime embeds the contract, the component, and the mock by calling
//! [`embed`]. Checking does not parse this file, and a mock export is not
//! required for `cslw check` to succeed.

use crate::lower::{component, handler, p_any, p_eq, send_up, state, str_lit};
use kith_runtime::ast::{Component, Contract, Phase, Program, Transition};
use serde_json::json;

pub const MODULE: &str = "./example.cslw";
pub const SERVICE: &str = "ExampleService";
pub const CONTRACT: &str = "ExampleContract";
pub const MOCK: &str = "ExampleMock";

/// Protocol the service and the mock both fulfill.
pub fn contract() -> Contract {
    Contract {
        kind: "contract".into(),
        name: CONTRACT.into(),
        phases: vec![Phase {
            kind: "phase".into(),
            name: "Ready".into(),
            start: true,
            transitions: vec![
                Transition {
                    kind: "in".into(),
                    pattern: p_eq(json!("Ping")),
                    target: "Ready".into(),
                },
                Transition {
                    kind: "out".into(),
                    pattern: p_any(),
                    target: "Ready".into(),
                },
            ],
        }],
        attributes: Vec::new(),
        metadata: Default::default(),
    }
}

fn fulfill(name: &str, reply: &str) -> Component {
    let mut declared = component(
        name,
        Vec::new(),
        Vec::new(),
        vec![state(
            "Ready",
            true,
            vec![handler(
                &["down"],
                p_eq(json!("Ping")),
                vec![send_up(str_lit(reply))],
            )],
        )],
    );
    declared.fulfills = vec![CONTRACT.into()];
    declared
}

/// Live component embedded for `ExampleService`.
pub fn service() -> Component {
    fulfill(SERVICE, "pong")
}

/// Stand-in embedded for `ExampleMock`. Checking does not require it.
pub fn mock() -> Component {
    fulfill(MOCK, "mock")
}

/// Embed the native service on the program the app runtime executes.
pub fn embed(program: &mut Program) {
    program.contracts.push(contract());
    program.components.push(service());
    program.components.push(mock());
}

#[cfg(test)]
mod tests {
    use super::*;

    // req:services-003
    // req:services-004
    #[test]
    fn embeds_the_native_service_contract_and_mock() {
        let mut program = Program {
            kind: "program".into(),
            imports: Vec::new(),
            exports: Vec::new(),
            decorators: Vec::new(),
            contracts: Vec::new(),
            components: Vec::new(),
            scenes: Vec::new(),
            functions: Vec::new(),
            rules: Vec::new(),
            host_kinds: Vec::new(),
        };
        embed(&mut program);
        assert_eq!(program.contracts[0].name, CONTRACT);
        let kinds: Vec<_> = program.contracts[0].phases[0]
            .transitions
            .iter()
            .map(|transition| transition.kind.as_str())
            .collect();
        assert_eq!(kinds, ["in", "out"]);
        assert_eq!(program.components[0].name, SERVICE);
        assert_eq!(program.components[0].fulfills, vec![CONTRACT.to_string()]);
        assert_eq!(program.components[1].name, MOCK);
        assert_eq!(program.components[1].fulfills, vec![CONTRACT.to_string()]);
        assert_eq!(MODULE, "./example.cslw");
    }
}
