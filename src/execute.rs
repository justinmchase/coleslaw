//! Execute an interpreted Kith program.
//!
//! Argv / config selection is resolved from the Process replies. JSON request
//! bodies for the counter scene are parsed here because `(json)` serializes and
//! neither Kith nor Uffda parses JSON. The scene still decides the response.

use crate::config::{resolve_config, Input};
use crate::error::Error;
use crate::interpret;
use crate::lower::{BodyField, Prepared, PreparedKind};
use kith_runtime::doc;
use kith_runtime::interpreter::World;
use serde_json::{json, Value as Json};
use std::time::Duration;

pub struct Execution {
    pub text: String,
    pub code: u8,
}

pub fn execute(
    prepared: Prepared,
    module: &Json,
    arguments: Vec<String>,
    environment: Vec<(String, String)>,
) -> Result<Execution, Error> {
    let mut world =
        World::live(prepared.program.clone()).map_err(|error| Error::new(error.to_string()))?;
    let pairs = environment
        .iter()
        .map(|(key, value)| (key.as_str(), value.as_str()))
        .collect::<Vec<_>>();
    world.replace_process(arguments, &pairs);
    let code = finish(&mut world, module, &prepared)?;
    // Application jobs write through Coleslaw Stdio (real process stdout).
    if prepared.kind == PreparedKind::Application {
        return Ok(Execution {
            text: String::new(),
            code,
        });
    }
    let text = doc::encode(&world.result_document()).unwrap_or_default();
    Ok(Execution {
        text: if text.is_empty() {
            String::new()
        } else {
            format!("{text}\n")
        },
        code,
    })
}

fn finish(world: &mut World, module: &Json, prepared: &Prepared) -> Result<u8, Error> {
    loop {
        world
            .run_until_idle()
            .map_err(|error| Error::new(error.to_string()))?;
        if let Some(code) = world.exit_code() {
            return Ok(code);
        }
        if feed(world, module, prepared)? {
            continue;
        }
        if drive_read(world, prepared)? {
            continue;
        }
        world
            .poll_io()
            .map_err(|error| Error::new(error.to_string()))?;
        if let Some(code) = world.exit_code() {
            return Ok(code);
        }
        let fired = world
            .fire_next_timer()
            .map_err(|error| Error::new(error.to_string()))?;
        if let Some(code) = world.exit_code() {
            return Ok(code);
        }
        if world.outstanding() == 0 && !world.listening() && !fired {
            return Ok(world.exit_code().unwrap_or(0));
        }
        if world.outstanding() > 0 || world.listening() {
            world
                .wait_io(Duration::from_millis(50))
                .map_err(|error| Error::new(error.to_string()))?;
        }
    }
}

fn feed(world: &mut World, module: &Json, prepared: &Prepared) -> Result<bool, Error> {
    let root = world.root_id();
    if prepared.kind == PreparedKind::Application && world.state(root) == Some("Select") {
        let argv = world
            .field(root, "argv")
            .and_then(Json::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(Json::as_str)
                    .map(str::to_string)
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        let message = interpret::select_message(module, &argv)?;
        world
            .send(root, message)
            .map_err(|error| Error::new(error.to_string()))?;
        return Ok(true);
    }
    if world.state(root) == Some("Config") {
        let message = config_message(world, module)?;
        world
            .send(root, message)
            .map_err(|error| Error::new(error.to_string()))?;
        return Ok(true);
    }
    if prepared.kind != PreparedKind::Counter || prepared.http_port.is_empty() {
        return Ok(false);
    }
    let Some(http) = http_actor(world, prepared) else {
        return Ok(false);
    };
    if world.state(http) != Some("Decode") {
        return Ok(false);
    }
    let decoding = world
        .field(http, "decoding")
        .and_then(Json::as_bool)
        .unwrap_or(false);
    if !decoding {
        return Ok(false);
    }
    let text = world
        .field(http, "bodyText")
        .and_then(Json::as_str)
        .unwrap_or("")
        .to_string();
    let message = match decode_body(&text, &prepared.body) {
        Ok(value) => json!(["Body", value]),
        Err(()) => json!(["BodyInvalid"]),
    };
    world
        .send(http, message)
        .map_err(|error| Error::new(error.to_string()))?;
    Ok(true)
}

/// Server's accepted socket is non-blocking, and a `Pull` before the body
/// arrives replies with EAGAIN instead of waiting. The header read also drops
/// body bytes that arrived in that same read. Wait briefly and pull again
/// until `Content-Length` bytes are in hand. This is not the Timer component.
fn drive_read(world: &mut World, prepared: &Prepared) -> Result<bool, Error> {
    if prepared.kind != PreparedKind::Counter || prepared.http_port.is_empty() {
        return Ok(false);
    }
    let Some(http) = http_actor(world, prepared) else {
        return Ok(false);
    };
    if world.state(http) != Some("Reading") {
        return Ok(false);
    }
    let chunks = world
        .field(http, "chunks")
        .and_then(Json::as_str)
        .unwrap_or("")
        .to_string();
    if let Some(length) = content_length(world.field(http, "requestHeaders")) {
        if chunks.len() == length {
            world
                .send(http, json!(["Complete"]))
                .map_err(|error| Error::new(error.to_string()))?;
            return Ok(true);
        }
    }
    let pull_again = world.field(http, "pullAgain").and_then(Json::as_bool) == Some(true);
    let need_pull = world.field(http, "needPull").and_then(Json::as_bool) == Some(true);
    if !pull_again && !need_pull {
        return Ok(false);
    }
    let pulls = world
        .field(http, "pulls")
        .and_then(Json::as_f64)
        .unwrap_or(0.0);
    let message = if pull_again && pulls >= 40.0 {
        json!(["GiveUp"])
    } else {
        if pull_again {
            std::thread::sleep(Duration::from_millis(50));
        }
        json!(["Pull"])
    };
    world
        .send(http, message)
        .map_err(|error| Error::new(error.to_string()))?;
    Ok(true)
}

/// The controller is a child of the mode component, which the application holds.
fn http_actor(world: &World, prepared: &Prepared) -> Option<kith_runtime::ActorId> {
    let root = world.root_id();
    let mode = world.child(root, &prepared.mode_component).or_else(|| {
        world
            .children_of_kind(root, &prepared.mode_component)
            .into_iter()
            .next()
    })?;
    world.child(mode, &prepared.http_port)
}

fn content_length(headers: Option<&Json>) -> Option<usize> {
    let headers = headers?.as_object()?;
    let value = headers
        .iter()
        .find_map(|(name, value)| name.eq_ignore_ascii_case("content-length").then_some(value))?;
    value.as_str()?.parse().ok()
}

fn config_message(world: &World, module: &Json) -> Result<Json, Error> {
    let root = world.root_id();
    let argv = world
        .field(root, "argv")
        .and_then(Json::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Json::as_str)
                .map(str::to_string)
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let mut environment = Vec::new();
    let mut host = "127.0.0.1".to_string();
    let mut port = 3000u16;
    if let Some(entries) = world.field(root, "env").and_then(Json::as_object) {
        for (name, value) in entries {
            let Some(text) = value.as_str() else {
                continue;
            };
            if text.is_empty() {
                continue;
            }
            if name == "HOST_NAME" {
                host = text.to_string();
            } else if name == "PORT" {
                port = text
                    .parse::<u16>()
                    .map_err(|_| Error::new("PORT must be a whole number from 0 through 65535"))?;
            }
            environment.push((name.clone(), text.to_string()));
        }
    }
    if !environment.iter().any(|(name, _)| name == "MODE") {
        if let Some(default) = mode_literal(module) {
            environment.push(("MODE".into(), default));
        }
    }
    if let Err(error) = resolve_config(
        module,
        &Input {
            arguments: argv,
            environment,
        },
    ) {
        return Ok(json!(["Invalid", error.to_string()]));
    }
    Ok(json!(["Selected", host, port]))
}

/// A setting whose pattern is only one string literal uses that literal when
/// Process has no value. `("api")` is that shape.
fn mode_literal(module: &Json) -> Option<String> {
    let program = crate::config::declarations(module)
        .find(|declaration| declaration.get("kind").and_then(Json::as_str) == Some("program"))?;
    let config_name = crate::config::segments(program.get("config")?);
    let config = crate::config::declaration(module, &config_name)?;
    let settings = config.get("settings")?.as_array()?;
    let mode = settings
        .iter()
        .find(|setting| setting.get("name").and_then(Json::as_str) == Some("mode"))?;
    string_literal(mode.get("pattern")?)
}

fn string_literal(pattern: &Json) -> Option<String> {
    match pattern.get("kind").and_then(Json::as_str)? {
        "equal" => pattern
            .pointer("/value/value")
            .and_then(Json::as_str)
            .map(str::to_string),
        "group" => string_literal(pattern.get("pattern")?),
        _ => None,
    }
}

fn decode_body(text: &str, fields: &[BodyField]) -> Result<Json, ()> {
    let value: Json = serde_json::from_str(text).map_err(|_| ())?;
    let Some(object) = value.as_object() else {
        return Err(());
    };
    if object.len() != fields.len() {
        return Err(());
    }
    let mut checked = serde_json::Map::new();
    for field in fields {
        let Some(item) = object.get(&field.name) else {
            return Err(());
        };
        let matches = match field.type_name.as_str() {
            "number" => item.is_number(),
            "string" => item.is_string(),
            _ => false,
        };
        if !matches {
            return Err(());
        }
        checked.insert(field.name.clone(), item.clone());
    }
    Ok(Json::Object(checked))
}
