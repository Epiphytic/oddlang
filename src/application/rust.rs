use super::graph::{Graph, Rejection, Step};
use crate::wire_schema::symbol;
use serde::Deserialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write,
    path::Path,
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Overlay {
    format: String,
    functions: Vec<Function>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Function {
    operation: String,
    path: Vec<String>,
}

fn rejection(out: &mut String, policy: &Rejection, indent: &str) {
    if let Some(message) = &policy.stderr {
        writeln!(out, "{indent}eprintln!(\"{{}}\", {message:?});").unwrap();
    } else if let Some(prefix) = &policy.error_prefix {
        writeln!(out, "{indent}eprintln!(\"{{}}{{}}\", {prefix:?}, _error);").unwrap();
    }
    writeln!(
        out,
        "{indent}return ::std::process::ExitCode::from({});",
        policy.exit
    )
    .unwrap();
}

fn guards(out: &mut String, guards: &[Step], functions: &BTreeMap<String, String>, indent: &str) {
    for guard in guards {
        let function = &functions[&guard.operation];
        writeln!(
            out,
            "{indent}let check: fn() -> ::std::result::Result<(), _> = ::{function};"
        )
        .unwrap();
        writeln!(out, "{indent}if let Err(_error) = check() {{").unwrap();
        rejection(out, &guard.on_error, &format!("{indent}    "));
        writeln!(out, "{indent}}}").unwrap();
    }
}

// A source produces the first value. Each later call takes ownership of that value.
fn text_call(out: &mut String, function: &str, arguments: Option<&[String]>, on_error: &Rejection) {
    let mut parameters = Vec::new();
    let mut inputs = Vec::new();
    if let Some(config) = arguments {
        parameters.push("String");
        inputs.push("text".to_owned());
        for literal in config {
            parameters.push("&str");
            inputs.push(format!("{literal:?}"));
        }
    }
    let parameter = parameters.join(", ");
    let argument = inputs.join(", ");
    writeln!(
        out,
        "        let call: fn({parameter}) -> ::std::result::Result<String, _> = ::{function};"
    )
    .unwrap();
    writeln!(out, "        let text = match call({argument}) {{").unwrap();
    out.push_str("            Ok(text) => text,\n            Err(_error) => {\n");
    rejection(out, on_error, "                ");
    out.push_str("            }\n        };\n");
}

pub(super) fn render(graph: &Graph, path: &Path) -> Result<String, String> {
    let overlay: Overlay = super::read(path)?;
    if overlay.format != "oddlang-application-rust-v1" {
        return Err("unsupported application Rust binding format".into());
    }
    let mut functions = BTreeMap::new();
    for function in overlay.functions {
        if function.path.len() < 2 || !function.path.iter().all(|part| symbol(part)) {
            return Err(format!(
                "invalid Rust function path for {}",
                function.operation
            ));
        }
        if functions
            .insert(function.operation, function.path.join("::"))
            .is_some()
        {
            return Err("duplicate Rust application binding".into());
        }
    }
    let expected = graph
        .operations
        .keys()
        .chain(
            graph
                .guards()
                .chain(graph.transforms())
                .map(|step| &step.operation),
        )
        .collect::<BTreeSet<_>>();
    if !functions.keys().eq(expected) {
        return Err("Rust functions must bind exactly the declared operations".into());
    }

    let mut out = String::from("fn main() -> ::std::process::ExitCode {\n");
    guards(&mut out, &graph.startup, &functions, "    ");
    out.push_str("    let args: Vec<_> = ::std::env::args_os().skip(1).collect();\n");
    for route in &graph.routes {
        let function = &functions[&route.operation];
        let op = &graph.operations[&route.operation];
        let words = route
            .argv
            .iter()
            .map(|arg| format!("{arg:?}"))
            .collect::<Vec<_>>()
            .join(", ");
        writeln!(out, "    if args.iter().map(|a| a.as_os_str()).eq([{words}].into_iter().map(::std::ffi::OsStr::new::<str>)) {{").unwrap();
        guards(&mut out, &route.guards, &functions, "        ");
        text_call(&mut out, function, None, &op.on_error);
        for transform in &route.transforms {
            text_call(
                &mut out,
                &functions[&transform.operation],
                Some(&transform.arguments),
                &transform.on_error,
            );
        }
        out.push_str("        println!(\"{}\", text);\n");
        writeln!(
            out,
            "        return ::std::process::ExitCode::from({});\n    }}",
            op.on_success.exit
        )
        .unwrap();
    }
    rejection(&mut out, &graph.unmatched, "    ");
    out.push_str("}\n");
    Ok(out)
}
