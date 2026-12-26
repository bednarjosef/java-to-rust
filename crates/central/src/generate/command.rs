//! What the program takes on its command line: a struct that the crate `clap` fills.

use super::text::escape;
use super::{Gen, snake};
use crate::ir::{Argument, Expr, ExprKind, Type};

/// The struct's name in the port.
const ARGS: &str = "Args";

impl Gen<'_> {
    /// The struct with a field for each argument, if `code` reads the command line.
    pub fn command_struct(&self, code: &str) -> String {
        let Some(command) = self.p.command.as_ref().filter(|_| super::mentions(code, ARGS)) else {
            return String::new();
        };
        let mut out = documented(&command.about);
        out.push_str("#[derive(Parser)]\n");
        let mut how = Vec::new();
        if command.arguments.iter().any(|a| a.ty.is_number()) {
            how.push("allow_negative_numbers = true".to_string());
        }
        if code.contains("Args::parse_from(") {
            how.push("no_binary_name = true".into());
        }
        out.push_str(&attribute("command", &how));
        out.push_str(&format!("struct {ARGS} {{\n"));
        for a in &command.arguments {
            out.push_str(&documented(&a.help));
            out.push_str(&attribute("arg", &described(a)));
            let ty = match &a.ty {
                Type::I64 => "i64",
                Type::F64 => "f64",
                Type::Bool => "bool",
                _ => "String",
            };
            let ty = match (a.many, a.optional) {
                (true, _) => format!("Vec<{ty}>"),
                (_, true) => format!("Option<{ty}>"),
                _ => ty.to_string(),
            };
            out.push_str(&format!("{}: {ty},\n", snake(&a.name)));
        }
        out.push_str("}\n\n");
        out
    }

    /// The code that reads the command line, or one of the arguments that were read.
    pub fn command_op(&mut self, name: &str, args: &[Expr]) -> String {
        match (name, args) {
            ("args.parse", []) => format!("{ARGS}::parse()"),
            ("args.parse", [list]) => {
                let list = self.own(list, self.f.of(list));
                format!("{ARGS}::parse_from({list})")
            }
            ("args.value", [from, Expr { kind: ExprKind::Str(field), .. }]) => {
                format!("{}.{}", self.on(from), snake(field))
            }
            _ => self.error(format!("the operation {name}")),
        }
    }
}

fn documented(text: &str) -> String {
    text.lines().map(|l| format!("/// {}\n", l.trim())).collect()
}

fn attribute(name: &str, how: &[String]) -> String {
    if how.is_empty() { String::new() } else { format!("#[{name}({})]\n", how.join(", ")) }
}

/// What the crate cannot tell from the field alone.
fn described(a: &Argument) -> Vec<String> {
    let mut out = Vec::new();
    let field = snake(&a.name);
    if let Some(c) = a.short {
        out.push(if field.starts_with(c) { "short".to_string() } else { format!("short = '{c}'") });
    }
    if let Some(long) = &a.long {
        let same = *long == field.replace('_', "-");
        out.push(if same { "long".to_string() } else { format!("long = \"{}\"", escape(long)) });
    }
    let option = a.short.is_some() || a.long.is_some();
    if a.many && option {
        out.push(if a.required { "required = true, num_args = 1.." } else { "num_args = 0.." }.into());
    } else if a.many && a.required {
        out.push("required = true".into());
    }
    if !a.choices.is_empty() {
        let list: Vec<String> = a.choices.iter().map(|c| format!("\"{}\"", escape(c))).collect();
        out.push(format!("value_parser = [{}]", list.join(", ")));
    }
    match a.default.as_ref().map(|e| &e.kind) {
        Some(ExprKind::Str(s)) => out.push(format!("default_value = \"{}\"", escape(s))),
        Some(ExprKind::Int(n)) => out.push(format!("default_value_t = {n}")),
        Some(ExprKind::Float(x)) => {
            let x = if x.contains(['.', 'e']) { x.clone() } else { format!("{x}.0") };
            out.push(format!("default_value_t = {x}"));
        }
        _ => {}
    }
    out
}
