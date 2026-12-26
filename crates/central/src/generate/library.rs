//! JSON documents, paths and files: what `serde_json` and `std` have for them.

use super::exceptions::Fate;
use super::expr::{reads, same_place, tight};
use super::ops::Items;
use super::{ATOM, Gen, Mode, UNARY, Val};
use crate::infer::{Shape, pure};
use crate::ir::*;

/// What a method can be called on, as it is.
fn base(v: &Val) -> String {
    let code = v.code.strip_prefix('&').filter(|_| v.prec == UNARY).unwrap_or(&v.code);
    tight(code, if code.len() < v.code.len() { ATOM } else { v.prec }, ATOM)
}

/// A number of bits, or how often: a literal is of the kind that is wanted.
fn bits((code, prec): &(String, u8), kind: &str) -> String {
    if code.bytes().all(|b| b.is_ascii_digit()) {
        code.clone()
    } else {
        format!("{} as {kind}", tight(code, *prec, super::AS))
    }
}

fn literal(e: &Expr) -> Option<&str> {
    if let ExprKind::Str(s) = &e.kind { Some(s) } else { None }
}

impl Gen<'_> {
    /// The document or the path that `e` is, to call something on.
    pub fn on(&mut self, e: &Expr) -> String {
        let v = self.val(e, false);
        let v = self.solid(v, false);
        base(&v)
    }

    /// The name or the position of a part.
    fn json_key(&mut self, name: &str, e: &Expr) -> String {
        if name.ends_with("_at") { self.index(e) } else { self.text_of(e) }
    }

    /// The elements or the fields of a document that a loop goes over: none if it is something else.
    pub fn document_items(&mut self, e: &Expr) -> Option<Items> {
        let ExprKind::Op(name, args) = &e.kind else { return None };
        let ty = self.f.of(e);
        if name == "regex.each" || name == "regex.each_found" {
            return Some(self.regex_items(name, args, self.f.arg(ty, 0)));
        }
        if name == "lines.all" || name == "lines.rest" {
            let code = match &args[0].kind {
                ExprKind::Op(of, _) if of == "lines.of" => self.val(&args[0], false).code,
                _ if name == "lines.all" => {
                    let v = self.own_as(&args[0], false, false);
                    tight(&v.0, v.1, ATOM)
                }
                _ => {
                    let v = self.container(&args[0], true);
                    format!("{}.by_ref()", base(&v))
                }
            };
            let elem = self.f.arg(ty, 0);
            return Some(Items {
                code,
                elem,
                mode: Mode::Ref,
                temp: false,
                pair: false,
                strs: true,
                parts: Vec::new(),
            });
        }
        let (node, how, elem) = match (name.as_str(), &args.first()?.kind) {
            ("json.array", _) => (&args[0], "as_array", self.f.arg(ty, 0)),
            ("map.entries" | "map.keys" | "map.values", ExprKind::Op(of, inner)) if of == "json.object" => {
                (&inner[0], "as_object", self.f.arg(ty, 0))
            }
            _ => return None,
        };
        let v = self.on(node);
        let mut code = format!("{v}.{how}().into_iter().flatten()");
        match name.as_str() {
            "map.keys" => code += ".map(|(key, _)| key)",
            "map.values" => code += ".map(|(_, value)| value)",
            _ => {}
        }
        let pair = name == "map.entries";
        Some(Items { code, elem, mode: Mode::Ref, temp: false, pair, strs: false, parts: Vec::new() })
    }

    pub fn json(&mut self, e: &Expr, name: &str, args: &[Expr]) -> Val {
        let ty = self.f.of(e);
        let own = |g: &Self, code: String| g.own_val(code, ATOM, ty);
        let test = |g: &mut Self, how: &str| {
            let v = g.on(&args[0]);
            g.own_val(format!("{v}.{how}()"), ATOM, ty)
        };
        match name {
            "json.get" | "json.get_at" => {
                let v = self.on(&args[0]);
                let key = self.json_key(name, &args[1]);
                Val { mode: Mode::Ref, null: true, ..own(self, format!("{v}.get({key})")) }
            }
            // What is not there is `Null`.
            "json.path" | "json.path_at" => {
                let v = self.on(&args[0]);
                let key = self.json_key(name, &args[1]);
                Val { mode: Mode::Place, ..own(self, format!("{v}[{key}]")) }
            }
            "json.has" | "json.has_at" => {
                let v = self.on(&args[0]);
                let key = self.json_key(name, &args[1]);
                own(self, format!("{v}.get({key}).is_some()"))
            }
            "json.has_value" | "json.has_value_at" => {
                let v = self.on(&args[0]);
                let key = self.json_key(name, &args[1]);
                self.own_val(format!("!{v}[{key}].is_null()"), UNARY, ty)
            }
            "json.is_missing" => {
                if let ExprKind::Op(from, parts) = &args[0].kind
                    && from.starts_with("json.path")
                {
                    let v = self.on(&parts[0]);
                    let key = self.json_key(from, &parts[1]);
                    return own(self, format!("{v}.get({key}).is_none()"));
                }
                test(self, "is_null")
            }
            "json.is_text" => test(self, "is_string"),
            "json.is_object" => test(self, "is_object"),
            "json.is_array" => test(self, "is_array"),
            "json.is_number" => test(self, "is_number"),
            "json.is_int" => test(self, "is_i64"),
            "json.is_float" => test(self, "is_f64"),
            "json.is_bool" => test(self, "is_boolean"),
            "json.is_null" => test(self, "is_null"),
            "json.is_container" => {
                let v = self.on(&args[0]);
                self.own_val(format!("{v}.is_object() || {v}.is_array()"), 40, ty)
            }
            "json.object" | "json.array" => {
                self.panics = true;
                let v = self.on(&args[0]);
                let how = if name == "json.object" { "as_object" } else { "as_array" };
                Val { mode: Mode::Ref, ..own(self, format!("{v}.{how}().unwrap()")) }
            }
            "json.len" => {
                self.helpers.insert("json_len");
                let v = self.val(&args[0], false);
                let v = self.adapt_ref(&v, false);
                self.own_val(format!("json_len({v}) as i32"), super::AS, ty)
            }
            "json.is_empty" => {
                self.helpers.insert("json_len");
                let v = self.val(&args[0], false);
                let v = self.adapt_ref(&v, false);
                self.own_val(format!("json_len({v}) == 0"), 50, ty)
            }
            // The text itself, or none if it is something else.
            "json.str" => {
                let v = self.on(&args[0]);
                Val { mode: Mode::Ref, null: true, ..own(self, format!("{v}.as_str()")) }
            }
            "json.text" => {
                self.helpers.insert("json_text");
                let v = self.val(&args[0], false);
                let v = self.adapt_ref(&v, false);
                own(self, format!("json_text({v})"))
            }
            "json.text_or" => {
                self.helpers.insert("json_text");
                let v = self.val(&args[0], false);
                let v = self.solid(v, false);
                let lent = self.adapt_ref(&v, false);
                if literal(&args[1]) == Some("") {
                    return own(self, format!("json_text({lent})"));
                }
                let other = self.own_as(&args[1], false, true).0;
                self.own_val(
                    format!("if {}.is_null() {{ {other} }} else {{ json_text({lent}) }}", base(&v)),
                    super::BLOCK,
                    ty,
                )
            }
            // A whole number that is written as `2.0` is one, too.
            "json.i32" | "json.i64" | "json.f64" | "json.bool" => {
                let v = self.on(&args[0]);
                match name {
                    "json.i32" => self.own_val(format!("{v}.as_f64().unwrap_or(0.0) as i32"), super::AS, ty),
                    "json.i64" => own(self, format!("{v}.as_i64().unwrap_or(0)")),
                    "json.f64" => own(self, format!("{v}.as_f64().unwrap_or(0.0)")),
                    _ => own(self, format!("{v}.as_bool().unwrap_or(false)")),
                }
            }
            "json.i32_or" | "json.i64_or" | "json.f64_or" | "json.bool_or" => {
                let v = self.on(&args[0]);
                let other = self.prim(&args[1]).0;
                own(
                    self,
                    match name {
                        "json.i32_or" => format!("{v}.as_f64().map_or({other}, |x| x as i32)"),
                        "json.i64_or" => format!("{v}.as_i64().unwrap_or({other})"),
                        "json.f64_or" => format!("{v}.as_f64().unwrap_or({other})"),
                        _ => format!("{v}.as_bool().unwrap_or({other})"),
                    },
                )
            }
            "json.fits_i32" => {
                let v = self.on(&args[0]);
                own(self, format!("{v}.as_i64().is_some_and(|x| i32::try_from(x).is_ok())"))
            }
            // What a message calls it.
            "json.kind" => {
                self.helpers.insert("json_kind");
                let v = self.val(&args[0], false);
                let v = self.adapt_ref(&v, false);
                own(self, format!("json_kind({v})"))
            }
            "json.pretty" => {
                let v = self.on(&args[0]);
                own(self, format!("format!(\"{{:#}}\", {v})"))
            }
            "json.of" => {
                let v = self.val(&args[0], false);
                let v = self.solid(v, false);
                let v = if self.is_text(v.ty) { self.adapt_ref(&v, false) } else { v.code };
                own(self, format!("Value::from({v})"))
            }
            "json.copy" => {
                let v = self.on(&args[0]);
                own(self, format!("{v}.clone()"))
            }
            "json.parse" => {
                let text = self.text_of(&args[0]);
                self.or_io(format!("serde_json::from_str::<Value>({text})"), ty)
            }
            "json.read" => {
                let path = self.path_of(&args[0]);
                if self.seen("Io").is_none() {
                    self.panics = true;
                    return own(
                        self,
                        format!(
                            "serde_json::from_str::<Value>(&fs::read_to_string({path}).unwrap()).unwrap()"
                        ),
                    );
                }
                self.or_io(
                    format!(
                        "fs::read_to_string({path}).and_then(|text| Ok(serde_json::from_str::<Value>(&text)?))"
                    ),
                    ty,
                )
            }
            _ => {
                let code = self.error(format!("the operation {name}"));
                own(self, code)
            }
        }
    }

    /// What reading or writing gives, or the failure that it is for the program.
    fn or_io(&mut self, code: String, ty: crate::infer::Ty) -> Val {
        match self.seen("Io") {
            Some(class) => {
                let error = self.library_error(&class, Some("error.to_string()".into()));
                let error = error.replace("error, )", "error)");
                let code = self.unfold(format!("{code}.map_err(|error| {error})"));
                self.own_val(code.0, code.1, ty)
            }
            None => {
                self.panics = true;
                self.own_val(format!("{code}.unwrap()"), ATOM, ty)
            }
        }
    }

    /// The path `e`, or the text that is one, as what takes paths takes it.
    fn path_of(&mut self, e: &Expr) -> String {
        // The name of a file is a path to those that take one.
        if let ExprKind::Op(name, args) = &e.kind
            && name == "path.of"
            && matches!(args[1..].first().map(|a| &a.kind), None | Some(ExprKind::Items(_)))
            && args[1..].iter().all(|a| matches!(&a.kind, ExprKind::Items(v) if v.is_empty()))
        {
            return self.text_of(&args[0]);
        }
        let v = self.val(e, false);
        self.adapt_ref(&v, false)
    }

    pub fn path(&mut self, e: &Expr, name: &str, args: &[Expr]) -> Val {
        let ty = self.f.of(e);
        let own = |g: &Self, code: String| g.own_val(code, ATOM, ty);
        match name {
            "path.of" => {
                let known = known_place(&args[0]);
                self.panics |= known.is_some_and(|k| k.ends_with(".unwrap()"));
                let first = known.map_or_else(|| self.text_of(&args[0]), str::to_string);
                let several = !matches!(args.get(1).map(|a| &a.kind), None | Some(ExprKind::Items(_)))
                    || matches!(args.get(1).map(|a| &a.kind), Some(ExprKind::Items(v)) if !v.is_empty());
                let mut code = match several {
                    _ if known.is_some() => first,
                    true => format!("Path::new({first})"),
                    false => format!("PathBuf::from({first})"),
                };
                let more = args[1..].iter().flat_map(|a| match &a.kind {
                    ExprKind::Items(items) | ExprKind::NewArray(items) => items.iter(),
                    _ => std::slice::from_ref(a).iter(),
                });
                for a in more {
                    code += &format!(".join({})", self.text_of(a));
                }
                own(self, code)
            }
            "path.join" => {
                let v = self.on(&args[0]);
                let next = self.path_of(&args[1]);
                own(self, format!("{v}.join({next})"))
            }
            "path.sibling" => {
                let v = self.on(&args[0]);
                let next = self.path_of(&args[1]);
                own(self, format!("{v}.with_file_name({next})"))
            }
            "path.parent" => {
                let v = self.on(&args[0]);
                Val { mode: Mode::Ref, null: true, ..own(self, format!("{v}.parent()")) }
            }
            "path.name" => {
                self.panics = true;
                let v = self.on(&args[0]);
                Val { mode: Mode::Ref, ..own(self, format!("Path::new({v}.file_name().unwrap())")) }
            }
            "path.text" => {
                if let ExprKind::Op(of, inner) = &args[0].kind
                    && of == "path.name"
                {
                    self.panics = true;
                    let v = self.on(&inner[0]);
                    let code = format!("{v}.file_name().unwrap().to_str().unwrap()");
                    return Val { mode: Mode::Ref, ..own(self, code) };
                }
                self.panics = true;
                let v = self.on(&args[0]);
                Val { mode: Mode::Ref, ..own(self, format!("{v}.to_str().unwrap()")) }
            }
            "path.starts_with" | "path.ends_with" => {
                let v = self.on(&args[0]);
                let part = self.path_of(&args[1]);
                own(self, format!("{v}.{}({part})", &name[5..]))
            }
            "path.is_absolute" => {
                let v = self.on(&args[0]);
                own(self, format!("{v}.is_absolute()"))
            }
            "path.absolute" => {
                let path = self.path_of(&args[0]);
                self.or_io(format!("std::path::absolute({path})"), ty)
            }
            "path.normal" => {
                self.helpers.insert("normalized");
                let path = self.path_of(&args[0]);
                own(self, format!("normalized({path})"))
            }
            "path.way" => {
                self.helpers.insert("way_between");
                self.panics = true;
                let (from, to) = (self.path_of(&args[0]), self.path_of(&args[1]));
                own(self, format!("way_between({from}, {to})"))
            }
            // What the names are of a path, of which each is a path as well.
            "path.count" | "path.at" | "path.part" | "path.names" => {
                self.helpers.insert("names_in");
                let path = self.path_of(&args[0]);
                let names = format!("names_in({path})");
                match name {
                    "path.count" => self.own_val(format!("{names}.count() as i32"), super::AS, ty),
                    "path.at" => {
                        self.panics = true;
                        let at = self.index(&args[1]);
                        Val { mode: Mode::Ref, ..own(self, format!("{names}.nth({at}).unwrap()")) }
                    }
                    "path.part" => {
                        let (from, to) = (self.index(&args[1]), self.index(&args[2]));
                        own(self, format!("{names}.take({to}).skip({from}).collect::<PathBuf>()"))
                    }
                    _ => own(self, format!("{names}.map(Path::to_path_buf).collect::<Vec<_>>()")),
                }
            }
            "path.root" => {
                let v = self.on(&args[0]);
                Val { null: true, ..own(self, format!("{v}.has_root().then(|| PathBuf::from(\"/\"))")) }
            }
            "path.relative_to" => {
                self.panics = true;
                let v = self.on(&args[0]);
                let from = self.path_of(&args[1]);
                Val { mode: Mode::Ref, ..own(self, format!("{v}.strip_prefix({from}).unwrap()")) }
            }
            // What is there itself, and not what it links to.
            "fs.itself" | "fs.itself_dir" | "fs.itself_file" => {
                let v = self.on(&args[0]);
                let test = match name {
                    "fs.itself" => ".is_ok()",
                    "fs.itself_dir" => ".is_ok_and(|of| of.is_dir())",
                    _ => ".is_ok_and(|of| of.is_file())",
                };
                own(self, format!("{v}.symlink_metadata(){test}"))
            }
            // When it was changed, in milliseconds, or zero if there is no such file.
            "fs.changed" => {
                self.panics = true;
                let path = self.path_of(&args[0]);
                let since = "at.duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64";
                own(
                    self,
                    format!("fs::metadata({path}).and_then(|of| of.modified()).map_or(0, |at| {since})"),
                )
            }
            "fs.exists" | "fs.is_dir" | "fs.is_file" | "fs.is_symlink" => {
                let text = *self.f.shape(self.f.of(&args[0])) == Shape::Str;
                let v = if text {
                    format!("std::path::Path::new({})", self.path_of(&args[0]))
                } else {
                    self.on(&args[0])
                };
                own(self, format!("{v}.{}()", &name[3..]))
            }
            "input.read_all" => self.or_io("std::io::read_to_string(std::io::stdin())".into(), ty),
            "input.read_line" => {
                self.panics = true;
                let code = "std::io::stdin().lines().next().map(Result::unwrap)".to_string();
                Val { null: true, ..self.own_val(code, ATOM, ty) }
            }
            "fs.read_text" => {
                let path = self.path_of(&args[0]);
                self.or_io(format!("fs::read_to_string({path})"), ty)
            }
            "fs.read_bytes" => {
                let path = self.path_of(&args[0]);
                let bytes = self.or_io(format!("fs::read({path})"), ty);
                if self.byte_type(ty) == "u8" {
                    return bytes;
                }
                own(self, format!("{}.iter().map(|&b| b as i8).collect::<Vec<i8>>()", base(&bytes)))
            }
            "fs.read_lines" => {
                let path = self.path_of(&args[0]);
                let text = self.or_io(format!("fs::read_to_string({path})"), ty);
                own(self, format!("{}.lines().map(str::to_string).collect::<Vec<_>>()", base(&text)))
            }
            "fs.write_text" | "fs.write_lines" | "fs.write_bytes" | "fs.append_text" | "fs.append_lines"
            | "fs.append_bytes" => {
                let path = self.path_of(&args[0]);
                let (what, bytes) = if name.ends_with("text") {
                    let text = self.text_of(&args[1]);
                    let plain = text.starts_with('"') && text.is_ascii();
                    (if plain { format!("b{text}") } else { format!("{text}.as_bytes()") }, text)
                } else if name.ends_with("bytes")
                    && let ExprKind::Items(items) | ExprKind::NewArray(items) = &args[1].kind
                    && let Some(all) = items.iter().map(byte).collect::<Option<Vec<String>>>()
                {
                    (format!("&[{}]", all.join(", ")), format!("[{}]", all.join(", ")))
                } else if name.ends_with("bytes") && self.byte_type(self.f.of(&args[1])) == "u8" {
                    let v = self.val(&args[1], false);
                    let v = self.solid(v, false);
                    (self.adapt_ref(&v, false), v.code)
                } else {
                    let items = self.source(&args[1]).code;
                    let items = if name.ends_with("lines") {
                        format!("{items}.map(|line| format!(\"{{line}}\\n\")).collect::<String>()")
                    } else {
                        format!("{items}.map(|b| b as u8).collect::<Vec<_>>()")
                    };
                    let ends = if name.ends_with("lines") { ".as_bytes()" } else { "" };
                    (format!("&{items}{ends}"), items)
                };
                if name.starts_with("fs.write") {
                    return self.or_io(format!("fs::write({path}, {bytes})"), ty);
                }
                let made = if matches!(args[2].kind, ExprKind::Bool(true)) { ".create(true)" } else { "" };
                self.or_io(
                    format!(
                        "fs::OpenOptions::new().append(true){made}.open({path}).and_then(|mut file| file.write_all({what}))"
                    ),
                    ty,
                )
            }
            "fs.create_dirs" => {
                let path = self.path_of(&args[0]);
                self.or_io(format!("fs::create_dir_all({path})"), ty)
            }
            // What there is one function for, which is given the path.
            "fs.create_dir_all" | "fs.create_dir" | "fs.read_link" | "fs.canonicalize" => {
                let path = self.path_of(&args[0]);
                self.or_io(format!("fs::{}({path})", &name[3..]), ty)
            }
            // A directory that has nothing in it is taken away, too.
            "fs.remove_any" | "fs.remove_there" | "fs.removed" => {
                let path = self.path_of(&args[0]);
                let removed = format!("fs::remove_file({path}).or_else(|_| fs::remove_dir({path}))");
                match name {
                    "fs.removed" => own(self, format!("{removed}.is_ok()")),
                    "fs.remove_any" => self.or_io(removed, ty),
                    _ => {
                        let done = self.or_io(format!("{removed}.map(|()| true)"), ty);
                        let v = self.on(&args[0]);
                        self.own_val(format!("{v}.exists() && {}", done.code), 40, ty)
                    }
                }
            }
            "fs.dir_made" | "fs.dirs_made" => {
                let path = self.path_of(&args[0]);
                let v = self.on(&args[0]);
                let made = if name == "fs.dir_made" { "create_dir" } else { "create_dir_all" };
                let made = format!("fs::{made}({path}).is_ok()");
                if name == "fs.dir_made" {
                    return own(self, made);
                }
                self.own_val(format!("!{v}.exists() && {made}"), 40, ty)
            }
            "fs.size" => {
                let path = self.path_of(&args[0]);
                let of = self.or_io(format!("fs::metadata({path})"), ty);
                self.own_val(format!("{}.len() as i64", base(&of)), super::AS, ty)
            }
            "fs.length" => {
                let path = self.path_of(&args[0]);
                own(self, format!("fs::metadata({path}).map_or(0, |of| of.len() as i64)"))
            }
            "fs.is_same" => {
                let (a, b) = (self.path_of(&args[0]), self.path_of(&args[1]));
                let a = self.or_io(format!("fs::canonicalize({a})"), ty);
                let b = self.or_io(format!("fs::canonicalize({b})"), ty);
                self.own_val(format!("{} == {}", a.code, b.code), 50, ty)
            }
            "fs.entries" => {
                let path = self.path_of(&args[0]);
                let listed = self.or_io(format!("fs::read_dir({path})"), ty);
                own(self, format!("{}.map(|entry| entry.unwrap().path()).collect::<Vec<_>>()", listed.code))
            }
            // A name for a new file or directory that no other program has.
            "path.temp" => {
                let (mut form, mut given) = (String::new(), Vec::new());
                for (i, a) in args.iter().enumerate() {
                    if i == 1 {
                        form += "-{}";
                        given.push("std::process::id()".into());
                    }
                    match &a.kind {
                        ExprKind::Str(s) if !s.contains(['{', '}', '"', '\\']) => form += s,
                        _ => {
                            form += "{}";
                            given.push(self.text_of(a));
                        }
                    }
                }
                if args.len() == 1 {
                    form += "-{}";
                    given.push("std::process::id()".into());
                }
                own(self, format!("std::env::temp_dir().join(format!(\"{form}\", {}))", given.join(", ")))
            }
            "path.separator" => Val { mode: Mode::Ref, ..own(self, "MAIN_SEPARATOR_STR".into()) },
            "path.separator_char" => own(self, "std::path::MAIN_SEPARATOR".into()),
            "fs.remove" => {
                let path = self.path_of(&args[0]);
                self.or_io(format!("fs::remove_file({path})"), ty)
            }
            // The paths in the directory.
            "fs.list" => {
                let path = self.path_of(&args[0]);
                let listed = self.or_io(format!("fs::read_dir({path})"), ty);
                own(self, format!("{}.map(|entry| entry.unwrap().path())", listed.code))
            }
            _ => {
                let code = self.error(format!("the operation {name}"));
                own(self, code)
            }
        }
    }

    /// A big number as `+` and the others take it: a value that is made here, or a loan; or the
    /// plain number that one is made of here.
    fn big_operand(&mut self, e: &Expr, plain: bool) -> String {
        if let ExprKind::Op(of, from) = &e.kind
            && of == "big.of"
            && plain
        {
            let mut from = &from[0];
            while let ExprKind::Cast(inner) = &from.kind
                && inner.ty.is_number()
                && from.ty == Type::I64
            {
                from = inner;
            }
            let v = self.prim(from);
            return tight(&v.0, v.1, UNARY);
        }
        let v = self.val(e, false);
        let v = self.solid(v, false);
        if v.mode == Mode::Own { tight(&v.code, v.prec, UNARY) } else { self.adapt_ref(&v, false) }
    }

    /// `x = x.add(a)` is `x += a` for a big number, which changes where it is.
    pub fn big_changed(&mut self, target: &Expr, value: &Expr) -> Option<String> {
        let ExprKind::Op(name, args) = &value.kind else { return None };
        let (sign, either) = match name.as_str() {
            "big.add" => ("+", true),
            "big.sub" => ("-", false),
            "big.mul" => ("*", true),
            "big.quotient" => ("/", false),
            "big.rest" => ("%", false),
            "big.div" | "big.rem" if crate::failures::apart_from_null(value).is_empty() => {
                (if name == "big.div" { "/" } else { "%" }, false)
            }
            "big.shl" => ("<<", false),
            "big.shr" => (">>", false),
            "big.and" => ("&", true),
            "big.or" => ("|", true),
            "big.xor" => ("^", true),
            _ => return None,
        };
        let by = match &args[..] {
            [first, by] if same_place(first, target) => by,
            [by, second] if either && same_place(second, target) => by,
            _ => return None,
        };
        // What it changes by is not lent from what changes, and is no part of the same objects.
        let mut apart = pure(target) && !reads(by, target);
        if !matches!(target.kind, ExprKind::Local(_)) {
            let alone = |e: &Expr| match &e.kind {
                ExprKind::Local(_) | ExprKind::Int(_) | ExprKind::Cast(_) => true,
                ExprKind::Op(name, _) => name.starts_with("big."),
                _ => false,
            };
            walk_expr(by, &mut |e| apart &= alone(e), &mut |_| {});
        }
        if !apart || self.f.null(self.f.of(target)) {
            return None;
        }
        let place = match &target.kind {
            ExprKind::Local(n) => {
                let l = self.locals.get(n)?;
                if l.mode != Mode::Own || l.null || l.boxed {
                    return None;
                }
                let name = l.rust.clone();
                self.touch_local(n);
                name
            }
            _ => {
                let v = self.val_as_is(target, true);
                if v.null || v.boxed || v.code.starts_with(['&', '{']) {
                    return None;
                }
                v.code
            }
        };
        let by = if name == "big.shl" || name == "big.shr" {
            self.prim(by).0
        } else {
            let plain = !matches!(sign, "&" | "|" | "^");
            self.big_operand(by, plain)
        };
        Some(format!("{place} {sign}= {by}"))
    }

    /// A big number and a literal, which does not say of which kind it is. Rust finds one, but too
    /// late for a method of the outcome, or for its sign.
    fn loosely(&mut self, code: String) -> String {
        if code.rsplit(' ').next().is_some_and(|n| n.bytes().all(|b| b.is_ascii_digit())) {
            self.loose.insert(code.clone());
        }
        code
    }

    /// Says of which kind the literals are, where that has to be known.
    pub fn with_kinds(&self, mut text: String) -> String {
        for code in &self.loose {
            text = text.replace(&format!("({code})."), &format!("({code}_i32)."));
            text = text.replace(&format!("-({code})"), &format!("-({code}_i32)"));
        }
        text
    }

    /// The digest of bytes, or how long one is.
    pub fn digest(&mut self, e: &Expr, name: &str, args: &[Expr]) -> Val {
        let ty = self.f.of(e);
        if name == "digest.size" {
            self.helpers.insert("digest_size");
            let of = self.text_of(&args[0]);
            return self.own_val(format!("digest_size({of})"), ATOM, ty);
        }
        let known = match &args[0].kind {
            ExprKind::Str(name) => crate::digests::named(name),
            _ => None,
        };
        let by = if known.is_none() { self.text_of(&args[0]) } else { String::new() };
        let v = self.val(&args[1], false);
        let v = self.solid(v, false);
        let mut bytes = self.adapt_ref(&v, false);
        if self.byte_type(v.ty) != "u8" {
            bytes =
                format!("&{}.iter().map(|&b| b as u8).collect::<Vec<u8>>()", tight(&v.code, v.prec, ATOM));
        }
        let made = match known {
            Some(digest) => format!("{}::digest({bytes}).to_vec()", digest.made),
            None => {
                self.helpers.insert("digest_by");
                format!("digest_by({by}, {bytes})")
            }
        };
        let code = if self.byte_type(ty) == "u8" {
            made
        } else {
            format!("{}.iter().map(|&b| b as i8).collect::<Vec<i8>>()", made.trim_end_matches(".to_vec()"))
        };
        self.made(code, ty)
    }

    /// Names of 128 bits.
    pub fn uuid(&mut self, e: &Expr, name: &str, args: &[Expr]) -> Val {
        let ty = self.f.of(e);
        let own = |g: &Self, code: String| g.own_val(code, ATOM, ty);
        match name {
            "uuid.parse" => {
                let text = self.text_of(&args[0]);
                self.parsed(name, format!("Uuid::parse_str({text})"), &args[0], ty)
            }
            "uuid.random" => own(self, "Uuid::new_v4()".into()),
            "uuid.of" => {
                let (high, low) = (self.prim(&args[0]), self.prim(&args[1]));
                own(self, format!("Uuid::from_u64_pair({}, {})", bits(&high, "u64"), bits(&low, "u64")))
            }
            "uuid.version" => {
                let of = self.on(&args[0]);
                self.own_val(format!("{of}.get_version_num() as {}", super::prim(&e.ty)), super::AS, ty)
            }
            "uuid.high" | "uuid.low" => {
                let of = self.on(&args[0]);
                let which = usize::from(name == "uuid.low");
                self.own_val(format!("{of}.as_u64_pair().{which} as i64"), super::AS, ty)
            }
            _ => {
                let code = self.error(format!("the operation {name}"));
                own(self, code)
            }
        }
    }

    pub fn big(&mut self, e: &Expr, name: &str, args: &[Expr]) -> Val {
        let ty = self.f.of(e);
        let sign = match name {
            "big.add" => "+",
            "big.sub" => "-",
            "big.mul" => "*",
            "big.div" | "big.quotient" => "/",
            "big.rem" | "big.rest" => "%",
            _ => "",
        };
        let fate = if matches!(name, "big.div" | "big.rem" | "big.mod")
            && crate::failures::apart_from_null(e).contains(&"Arithmetic")
        {
            let class = self.failure_class("Arithmetic");
            self.fate(&class, true)
        } else {
            Fate::Bare
        };
        if !matches!(fate, Fate::Bare | Fate::End) {
            let class = self.failure_class("Arithmetic");
            let message = "\"BigInteger divide by zero\"".to_string();
            if name == "big.div" {
                let (a, b) = (self.on(&args[0]), self.big_operand(&args[1], false));
                let b = if b.starts_with('&') { b } else { format!("&{b}") };
                let code = self.or_failure(format!("{a}.checked_div({b})"), fate, &class, Some(message));
                return self.own_val(code, ATOM, ty);
            }
            let (a, b) = (self.on(&args[0]), self.val(&args[1], false));
            let b = self.adapt_ref(&b, false);
            let how = if name == "big.mod" { "a.mod_floor(b)" } else { "a % b" };
            let found = format!("Some({b}).filter(|b| **b != BigInt::ZERO)");
            let divisor = self.or_failure(found, fate, &class, Some(message));
            let how = how.replace("a", &a).replace("b", &divisor);
            return self.own_val(how, 80, ty);
        }
        if !sign.is_empty() {
            let (a, b) = (self.big_operand(&args[0], false), self.big_operand(&args[1], true));
            let code = self.loosely(format!("{a} {sign} {b}"));
            return self.own_val(code, if "+-".contains(sign) { 75 } else { 80 }, ty);
        }
        let own = |g: &Self, code: String| g.own_val(code, ATOM, ty);
        match name {
            "big.parse" => {
                let text = self.on(&args[0]);
                self.parsed(name, format!("{text}.parse::<BigInt>()"), &args[0], ty)
            }
            "big.of" if matches!(args[0].kind, ExprKind::Int(0)) => own(self, "BigInt::ZERO".into()),
            "big.of" => {
                let v = self.prim(&args[0]).0;
                let wide = v.replace('_', "").parse::<i64>().is_ok_and(|n| i32::try_from(n).is_err());
                own(self, format!("BigInt::from({v}{})", if wide { "_i64" } else { "" }))
            }
            "big.mod" => {
                let (a, b) = (self.on(&args[0]), self.val(&args[1], false));
                let b = self.adapt_ref(&b, false);
                own(self, format!("{a}.mod_floor({b})"))
            }
            "big.pow" => {
                let a = self.on(&args[0]);
                let n = self.prim(&args[1]);
                own(self, format!("{a}.pow({})", bits(&n, "u32")))
            }
            "big.neg" => {
                let a = self.big_operand(&args[0], false);
                self.own_val(format!("-{a}"), UNARY, ty)
            }
            "big.abs" => {
                let a = self.on(&args[0]);
                own(self, format!("{a}.abs()"))
            }
            "big.sign" => {
                let a = self.on(&args[0]);
                self.own_val(format!("{a}.cmp(&BigInt::ZERO) as i32"), super::AS, ty)
            }
            "big.i32" | "big.i64" => {
                self.panics = true;
                let v = self.val(&args[0], false);
                let v = self.adapt_ref(&v, false);
                own(self, format!("{}::try_from({v}).unwrap()", &name[4..]))
            }
            "big.exact_i32" | "big.exact_i64" => {
                let v = self.val(&args[0], false);
                let v = self.adapt_ref(&v, false);
                let kind = &name[10..];
                let of = if kind == "i32" { "int" } else { "long" };
                let Some(class) = self.seen("Arithmetic") else {
                    self.panics = true;
                    return own(self, format!("{kind}::try_from({v}).unwrap()"));
                };
                let error = self.library_error(&class, Some(format!("\"BigInteger out of {of} range\"")));
                let code = self.unfold(format!("{kind}::try_from({v}).map_err(|_| {error})"));
                self.own_val(code.0, code.1, ty)
            }
            "big.shl" | "big.shr" => {
                let a = self.big_operand(&args[0], false);
                let n = self.prim(&args[1]);
                let sign = if name == "big.shl" { "<<" } else { ">>" };
                let code = self.loosely(format!("{a} {sign} {}", tight(&n.0, n.1, 71)));
                self.own_val(code, 70, ty)
            }
            "big.and" | "big.or" | "big.xor" => {
                let (sign, prec) = match name {
                    "big.and" => ("&", 65),
                    "big.xor" => ("^", 60),
                    _ => ("|", 55),
                };
                let (a, b) = (self.big_operand(&args[0], false), self.big_operand(&args[1], false));
                self.own_val(format!("{a} {sign} {b}"), prec, ty)
            }
            "big.not" => {
                let a = self.big_operand(&args[0], false);
                self.own_val(format!("!{a}"), UNARY, ty)
            }
            "big.bit" => {
                let a = self.on(&args[0]);
                let n = self.prim(&args[1]);
                own(self, format!("{a}.bit({})", bits(&n, "u64")))
            }
            "big.gcd" => {
                let [a, b] = [0, 1].map(|i| {
                    let v = self.val(&args[i], false);
                    self.adapt_ref(&v, false)
                });
                own(self, format!("Integer::gcd({a}, {b})"))
            }
            "big.mod_pow" => {
                let a = self.on(&args[0]);
                let [n, m] = [1, 2].map(|i| {
                    let v = self.val(&args[i], false);
                    self.adapt_ref(&v, false)
                });
                own(self, format!("{a}.modpow({n}, {m})"))
            }
            "big.sqrt" => {
                self.panics = true;
                let a = self.on(&args[0]);
                own(self, format!("{a}.sqrt()"))
            }
            "big.to_radix" => {
                let a = self.on(&args[0]);
                let radix = self.radix(&args[1]);
                own(self, format!("{a}.to_str_radix({radix})"))
            }
            "big.f64" => {
                self.panics = true;
                let a = self.on(&args[0]);
                own(self, format!("{a}.to_f64().unwrap()"))
            }
            "big.bits" => {
                let a = self.on(&args[0]);
                self.own_val(format!("{a}.bits() as i32"), super::AS, ty)
            }
            "big.min" | "big.max" => {
                let (a, b) = (self.own_as(&args[0], false, false), self.own_as(&args[1], false, false).0);
                own(self, format!("{}.{}({b})", tight(&a.0, a.1, ATOM), &name[4..]))
            }
            _ => {
                let code = self.error(format!("the operation {name}"));
                own(self, code)
            }
        }
    }

    /// The function that finds a file of the program by its name.
    pub fn resource_function(&self) -> String {
        let arms: String = self
            .p
            .resources
            .keys()
            .map(|name| format!("{name:?} => Some({}),\n", super::ops::included(name)))
            .collect();
        format!(
            "/// The text of a file that is part of the program.\n\
             fn resource(name: &str) -> Option<&'static str> {{\nmatch name {{\n{arms}_ => None,\n}}\n}}\n\n"
        )
    }

    /// The type that a library's value is compared by, sorted by or kept by.
    pub fn library_has(&self, shape: &Shape, what: &str) -> bool {
        let Shape::Lib(name) = shape else { return true };
        crate::kinds::kind(name).is_some_and(|k| what == "Eq" || k.traits.contains(&what))
    }
}

/// The directory that a program asks its machine for, as a path.
pub fn known_place(e: &Expr) -> Option<&'static str> {
    let ExprKind::Op(op, args) = &e.kind else { return None };
    let ExprKind::Str(asked) = &args.first().filter(|_| op == "sys.known")?.kind else { return None };
    Some(match asked.as_str() {
        "user.dir" => "std::env::current_dir().unwrap()",
        "user.home" => "std::env::home_dir().unwrap()",
        "java.io.tmpdir" => "std::env::temp_dir()",
        _ => return None,
    })
}

/// `System.getProperty("os.name").toLowerCase().contains("win")`: which system the program is made for.
pub fn made_for(op: &str, args: &[Expr]) -> Option<&'static str> {
    let [of, Expr { kind: ExprKind::Str(part), .. }] = args else { return None };
    let (of, lower) = match &of.kind {
        ExprKind::Op(name, of) if name == "str.lower" => (&of[0], true),
        _ => (of, false),
    };
    let ExprKind::Op(known, asked) = &of.kind else { return None };
    if known != "sys.known" || !matches!(&asked[0].kind, ExprKind::Str(s) if s == "os.name") {
        return None;
    }
    let holds = |name: &str| {
        let name = if lower { name.to_lowercase() } else { name.to_string() };
        match op {
            "str.contains" => name.contains(part.as_str()),
            "str.starts_with" => name.starts_with(part.as_str()),
            "equals" => name == *part,
            _ => false,
        }
    };
    match ["Windows", "Mac OS X", "Linux"].map(holds) {
        [true, false, false] => Some("cfg!(windows)"),
        [false, true, false] => Some("cfg!(target_os = \"macos\")"),
        [false, false, true] => Some("cfg!(target_os = \"linux\")"),
        _ => None,
    }
}

/// A number that is a byte, as one that has no sign.
fn byte(e: &Expr) -> Option<String> {
    match &e.kind {
        ExprKind::Int(n) => Some((*n as u8).to_string()),
        ExprKind::Cast(of) => byte(of),
        _ => None,
    }
}
