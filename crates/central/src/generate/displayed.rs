//! Failures that say what they hold. The program's own exceptions word their message when they are made,
//! from what they are given; here a failure holds that instead, and says it when it is shown:
//! `Error::Short { missing } => write!(f, "short by {missing}")`. Asked for its message, it is shown,
//! `{e}`. And it is made by its name where it is needed, `Error::Short { missing: 3 }`, not by a function
//! that does nothing else.

use super::edits::{At, Edits, at};
use super::syntax::{all_functions, arguments, bare, is_name, parsed};
use super::typed::{Locals, Types};
use crate::visit::{self, Visit};
use hashbrown::{HashMap, HashSet};
use quote::ToTokens;
use syn::{Expr, FnArg, Lit, Pat, ReturnType, Stmt};

/// The program with the change, and the functions that are not as they were.
type Changed = Option<(String, HashSet<String>)>;

/// What a failure gets more of at most so that it can say what it is.
const MORE: usize = 2;

/// How often a function that turns a text into one of the failure's own is worth having.
const OFTEN: usize = 3;

const FORMATS: [&str; 9] =
    ["format", "print", "println", "eprint", "eprintln", "write", "writeln", "panic", "unreachable"];

/// The failures of a program.
struct Errors<'a> {
    kinds: &'a syn::ItemEnum,
    own: Vec<&'a syn::ImplItemFn>,
    /// Where the block with those ends.
    end: usize,
    /// What shows one.
    fmt: Option<&'a syn::ImplItemFn>,
}

impl Errors<'_> {
    fn find(file: &syn::File) -> Option<Errors<'_>> {
        let kinds = file.items.iter().find_map(|i| match i {
            syn::Item::Enum(e) if e.ident == "Error" => Some(e),
            _ => None,
        })?;
        let mut out = Errors { kinds, own: Vec::new(), end: at(kinds).end, fmt: None };
        for item in &file.items {
            let syn::Item::Impl(i) = item else { continue };
            if i.self_ty.to_token_stream().to_string() != "Error" {
                continue;
            }
            let mut functions = i.items.iter().filter_map(|f| match f {
                syn::ImplItem::Fn(f) => Some(f),
                _ => None,
            });
            match &i.trait_ {
                None => {
                    out.own.extend(functions);
                    out.end = at(i).end;
                }
                Some((_, of, _)) if of.segments.last().is_some_and(|s| s.ident == "Display") => {
                    out.fmt = functions.next_back();
                }
                _ => {}
            }
        }
        Some(out)
    }
}

/// The arms of a function that only looks which kind something is.
fn arms(f: &syn::ImplItemFn) -> Option<&[syn::Arm]> {
    match &f.block.stmts[..] {
        [Stmt::Expr(Expr::Match(m), None)] if is_name(&m.expr, "self") => Some(&m.arms),
        _ => None,
    }
}

/// The program whose failures are shown as what they say, where they are only asked for that.
pub fn shown(text: &str, refused: &HashSet<String>) -> Changed {
    let file = parsed(text)?;
    let errors = Errors::find(&file)?;
    let message = errors.own.iter().find(|f| f.sig.ident == "message").filter(|_| errors.fmt.is_none())?;
    let ReturnType::Type(_, gives) = &message.sig.output else { return None };
    let arms = arms(message)?;
    let known = all_functions(&file).filter(|f| f.2.ident == "message").count();
    if known > 1
        || gives.to_token_stream().to_string() != "& str"
        || !arms.iter().all(|a| is_name(&a.body, "message") && a.guard.is_none())
        || text.contains("Error::message")
    {
        return None;
    }
    let mut asked = Asked { edits: Edits::new(text), found: false };
    let mut changed = HashSet::new();
    for (of, _, sig, block) in all_functions(&file) {
        asked.found = false;
        asked.visit_block(block);
        if asked.found {
            changed.insert(format!("{of}::{}", sig.ident));
        }
    }
    if !changed.is_disjoint(refused) {
        return None;
    }
    let mut edits = asked.edits;
    edits.without(at(*message));
    let kinds: Vec<&str> = arms.iter().map(|a| &text[at(&a.pat)]).collect();
    Some((with_fmt(edits, errors.end, &kinds), changed))
}

/// Has failures of these kinds shown as their message, with the changes that there are.
fn with_fmt(mut edits: Edits, end: usize, kinds: &[&str]) -> String {
    let shows = format!(
        "\n\nimpl fmt::Display for Error {{\nfn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {{\n\
         match self {{\n{} => f.write_str(message),\n}}\n}}\n}}",
        kinds.join(" | ")
    );
    edits.put(end..end, shows);
    let text = edits.all();
    let new = edits.rendered(&(0..text.len()));
    if text.contains("use std::fmt;") || text.contains("use std::fmt::{self") {
        new
    } else if text.contains("use std::fmt::Write;") {
        new.replacen("use std::fmt::Write;", "use std::fmt::{self, Write};", 1)
    } else {
        format!("use std::fmt;\n{new}")
    }
}

/// The program whose failures can be shown, if nothing asks one for its message and each has one.
fn showing(text: &str) -> Option<String> {
    let file = parsed(text)?;
    let errors = Errors::find(&file)?;
    if errors.fmt.is_some() || errors.own.iter().any(|f| f.sig.ident == "message") {
        return None;
    }
    let is_text = |f: &syn::Field| f.ty.to_token_stream().to_string() == "String";
    let pattern = |v: &syn::Variant| match &v.fields {
        syn::Fields::Named(all) => {
            let said = all.named.iter().find(|f| f.ident.as_ref().is_some_and(|i| i == "message"))?;
            let rest = if all.named.len() > 1 { ", .." } else { "" };
            is_text(said).then(|| format!("Self::{} {{ message{rest} }}", v.ident))
        }
        syn::Fields::Unnamed(all) => (all.unnamed.len() == 1 && is_text(&all.unnamed[0]))
            .then(|| format!("Self::{}(message)", v.ident)),
        syn::Fields::Unit => None,
    };
    let kinds: Option<Vec<String>> = errors.kinds.variants.iter().map(pattern).collect();
    let kinds = kinds?;
    Some(with_fmt(Edits::new(text), errors.end, &kinds.iter().map(String::as_str).collect::<Vec<_>>()))
}

/// What a failure is asked for its message with.
fn message_of(e: &Expr) -> Option<&Expr> {
    match e {
        Expr::MethodCall(m) if m.method == "message" && m.args.is_empty() => Some(&m.receiver),
        _ => None,
    }
}

/// Whether a macro makes a text whose parts are all as they are, without a width or the like.
fn plain_format(m: &syn::Macro) -> bool {
    let known = m.path.get_ident().is_some_and(|i| FORMATS.contains(&i.to_string().as_str()));
    let text = |e: &&Expr| match e {
        Expr::Lit(syn::ExprLit { lit: Lit::Str(s), .. }) => Some(s.value()),
        _ => None,
    };
    known
        && arguments(m)
            .is_some_and(|all| all.iter().find_map(text).is_some_and(|t| !t.replace("{{", "").contains("{:")))
}

/// Finds where failures are asked for their messages, and shows them there.
struct Asked<'t> {
    edits: Edits<'t>,
    found: bool,
}

impl Asked<'_> {
    /// Puts something else in the place of the question.
    fn instead(&mut self, asks: &Expr, of: &Expr, lent: bool, then: &str) {
        self.found = true;
        if lent {
            let start = at(asks).start;
            self.edits.put(start..start, "&");
        }
        self.edits.put(at(of).end..at(asks).end, then);
        self.visit_expr(of);
    }

    /// What a function or an operator is given.
    fn given(&mut self, e: &Expr) {
        match message_of(e) {
            Some(of) => self.instead(e, of, true, ".to_string()"),
            None => self.visit_expr(e),
        }
    }
}

impl<'a> Visit<'a> for Asked<'_> {
    fn visit_expr(&mut self, e: &'a Expr) {
        if let Some(of) = message_of(e) {
            return self.instead(e, of, false, ".to_string()");
        }
        match e {
            Expr::MethodCall(m) => {
                let owned = ["to_string", "to_owned"].iter().any(|n| m.method == n);
                match message_of(&m.receiver).filter(|_| owned) {
                    Some(of) => self.instead(e, of, false, ".to_string()"),
                    None => self.visit_expr(&m.receiver),
                }
                m.args.iter().for_each(|a| self.given(a));
            }
            Expr::Call(c) => {
                self.visit_expr(&c.func);
                c.args.iter().for_each(|a| self.given(a));
            }
            _ => visit::visit_expr(self, e),
        }
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        let plain = plain_format(m);
        for a in arguments(m).into_iter().flatten() {
            match message_of(a).filter(|_| plain) {
                Some(of) => self.instead(a, of, false, ""),
                None => self.visit_expr(a),
            }
        }
    }
}

/// The program whose failures hold what their messages are made of, and not those.
pub fn displayed(text: &str, refused: &HashSet<String>) -> Changed {
    let kinds: Vec<String> =
        Errors::find(&*parsed(text)?)?.kinds.variants.iter().map(|v| v.ident.to_string()).collect();
    let mut now = showing(text).unwrap_or_else(|| text.to_string());
    let mut changed = HashSet::new();
    for kind in kinds {
        if let Some((new, more)) = says(&now, &kind, refused) {
            changed.extend(more);
            now = new;
        }
    }
    (!changed.is_empty()).then_some((now, changed))
}

/// How a kind of failure is made: by a function that words its message.
struct Maker<'a> {
    function: &'a syn::ImplItemFn,
    makes: &'a syn::ExprStruct,
    /// The statement that words it, unless it is worded where the failure gets it.
    words: Option<&'a Stmt>,
    /// The text, with the names of what is in it.
    says: At,
    names: Vec<String>,
}

/// The names in a format whose parts are all names.
fn names(format: &str) -> Option<Vec<String>> {
    let mut out: Vec<String> = Vec::new();
    for part in format.replace("{{", "").replace("}}", "").split('{').skip(1) {
        let name = part.split(['}', ':']).next()?;
        if syn::parse_str::<syn::Ident>(name).is_err() {
            return None;
        }
        if !out.iter().any(|n| n == name) {
            out.push(name.to_string());
        }
    }
    Some(out)
}

/// The text that an expression makes of names only.
fn format_of(e: &Expr) -> Option<(At, Vec<String>)> {
    let (text, whole) = match e {
        Expr::Macro(m) if m.mac.path.is_ident("format") => match &arguments(&m.mac)?[..] {
            [text] => (*text, true),
            _ => return None,
        },
        Expr::MethodCall(m) if m.method == "to_string" => (&*m.receiver, false),
        _ => return None,
    };
    let Expr::Lit(syn::ExprLit { lit: Lit::Str(s), .. }) = text else { return None };
    match whole {
        true => Some((at(text), names(&s.value())?)),
        false => (!s.value().contains(['{', '}'])).then(|| (at(text), Vec::new())),
    }
}

impl<'a> Maker<'a> {
    fn find(errors: &Errors<'a>, file: &syn::File, kind: &str) -> Option<Maker<'a>> {
        let mut made = Made { kind, of: String::new(), found: 0 };
        for (of, _, _, block) in all_functions(file) {
            made.of = of;
            made.visit_block(block);
        }
        if made.found != 1 {
            return None;
        }
        errors.own.iter().filter(|f| f.sig.receiver().is_none()).find_map(|f| {
            let (words, last) = match &f.block.stmts[..] {
                [last] => (None, last),
                [words, last] => (Some(words), last),
                _ => return None,
            };
            let Stmt::Expr(Expr::Struct(makes), None) = last else { return None };
            if !is_kind(&makes.path, kind, "Error") {
                return None;
            }
            let message = makes.fields.iter().find(|f| is_member(&f.member, "message"))?;
            let worded = match words {
                None => &message.expr,
                Some(Stmt::Local(l)) if is_name(&message.expr, "message") => match (&l.pat, &l.init) {
                    (Pat::Ident(p), Some(i)) if p.ident == "message" && i.diverge.is_none() => &*i.expr,
                    _ => return None,
                },
                Some(_) => return None,
            };
            let (says, names) = format_of(worded)?;
            Some(Maker { function: f, makes, words, says, names })
        })
    }

    /// The parameters of the function, with their types.
    fn params(&self) -> Vec<(String, &'a syn::Type)> {
        let inputs = self.function.sig.inputs.iter();
        let params = inputs.filter_map(|i| match i {
            FnArg::Typed(p) => match &*p.pat {
                Pat::Ident(n) => Some((n.ident.to_string(), &*p.ty)),
                _ => None,
            },
            FnArg::Receiver(_) => None,
        });
        params.collect()
    }

    /// The field that gets a parameter as it is.
    fn holds(&self, param: &str) -> Option<String> {
        let gets = |e: &Expr| match e {
            Expr::MethodCall(m) if ["to_string", "clone"].iter().any(|n| m.method == n) => {
                is_name(&m.receiver, param)
            }
            Expr::Call(c) if c.func.to_token_stream().to_string() == "Box :: new" => {
                c.args.first().is_some_and(|a| is_name(a, param))
            }
            e => is_name(e, param),
        };
        let field = self.makes.fields.iter().find(|f| gets(&f.expr) && !is_member(&f.member, "message"))?;
        Some(field.member.to_token_stream().to_string())
    }
}

/// Counts where failures of a kind are made.
struct Made<'k> {
    kind: &'k str,
    of: String,
    found: usize,
}

impl<'a> Visit<'a> for Made<'_> {
    fn visit_expr(&mut self, e: &'a Expr) {
        if let Expr::Struct(s) = e {
            self.found += usize::from(is_kind(&s.path, self.kind, &self.of));
        }
        visit::visit_expr(self, e);
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        arguments(m).into_iter().flatten().for_each(|e| self.visit_expr(e));
    }
}

/// Whether a path in the code of `of` is `Error::Kind`.
fn is_kind(path: &syn::Path, kind: &str, of: &str) -> bool {
    let names: Vec<String> = path.segments.iter().map(|s| s.ident.to_string()).collect();
    matches!(&names[..], [error, k] if k == kind && (error == "Error" || error == "Self" && of == "Error"))
}

fn is_member(m: &syn::Member, name: &str) -> bool {
    matches!(m, syn::Member::Named(i) if i == name)
}

/// The program where failures of the kind say what they hold.
fn says(text: &str, kind: &str, refused: &HashSet<String>) -> Changed {
    let file = parsed(text)?;
    let errors = Errors::find(&file)?;
    let variant = errors.kinds.variants.iter().find(|v| v.ident == kind)?;
    let syn::Fields::Named(fields) = &variant.fields else { return None };
    let is_message = |f: &&syn::Field| f.ident.as_ref().is_some_and(|i| i == "message");
    let message = fields.named.iter().find(is_message)?;
    if message.ty.to_token_stream().to_string() != "String"
        || errors.own.iter().any(|f| f.sig.ident == "message")
    {
        return None;
    }
    let maker = Maker::find(&errors, &file, kind)?;
    let params = maker.params();
    // What the message has that the failure does not hold yet, and what its text calls what is held.
    let mut more: Vec<(&String, String, String)> = Vec::new();
    let mut says = text[maker.says.clone()].to_string();
    let mut held: Vec<String> = Vec::new();
    for name in &maker.names {
        if !name.contains(|c: char| c.is_lowercase()) {
            continue;
        }
        let (param, ty) = params.iter().find(|(n, _)| n == name)?;
        if let Some(field) = maker.holds(param) {
            for end in ['}', ':'] {
                says = says.replace(&format!("{{{name}{end}"), &format!("{{{field}{end}"));
            }
            held.push(field);
            continue;
        }
        let ty = text[at(*ty)].to_string();
        let (ty, gets) = match ty.as_str() {
            "&str" => ("String".to_string(), format!("{param}: {param}.to_string()")),
            "&'static str" => (ty, param.clone()),
            other if other.contains(['&', '\'']) || other.contains("impl ") => return None,
            _ => (ty, param.clone()),
        };
        held.push(param.clone());
        more.push((param, ty, gets));
    }
    let taken =
        |n: &str| fields.named.iter().any(|f| f.ident.as_ref().is_some_and(|i| i == n && n != "message"));
    if more.len() > MORE || more.iter().any(|(n, ..)| taken(n)) {
        return None;
    }
    let mut edits = Edits::new(text);
    let rest = |gets: bool| {
        let all = fields.named.iter().filter(|f| !is_message(f)).map(|f| text[at(f)].to_string());
        let own = more.iter().map(|(n, ty, code)| if gets { code.clone() } else { format!("{n}: {ty}") });
        let mut all: Vec<String> = match gets {
            true => {
                let old = maker.makes.fields.iter().filter(|f| !is_member(&f.member, "message"));
                old.map(|f| text[at(f)].to_string()).collect()
            }
            false => all.collect(),
        };
        all.extend(own);
        all
    };
    let list = rest(false).join(", ");
    edits.instead(at(fields), if list.is_empty() { String::new() } else { format!("{{ {list} }}") });
    let path = &text[at(&maker.makes.path)];
    let list = rest(true).join(", ");
    let made = if list.is_empty() { path.to_string() } else { format!("{path} {{ {list} }}") };
    maker.words.iter().for_each(|s| edits.without(at(*s)));
    edits.instead(at(maker.makes), made);
    let count = rest(false).len();
    held.dedup();
    let bare_kind = count == 0;
    show(text, errors.fmt?, kind, &says, &held, count, &mut edits)?;
    // Where failures of the kind are taken apart.
    let types = Types::new(&file);
    let mut changed = HashSet::from([format!("Error::{}", maker.function.sig.ident)]);
    for (of, of_trait, sig, block) in all_functions(&file) {
        if of == "Error" && of_trait {
            continue;
        }
        let locals = Locals::new(&of, sig, block);
        let mut look = Caught {
            text,
            kind,
            of: &of,
            types: &types,
            locals: &locals,
            edits: &mut edits,
            more: !more.is_empty(),
            bare_kind,
            found: false,
            wrong: false,
        };
        look.visit_block(block);
        if look.wrong {
            return None;
        }
        if look.found {
            changed.insert(format!("{of}::{}", sig.ident));
        }
    }
    changed.is_disjoint(refused).then(|| (edits.rendered(&(0..text.len())), changed))
}

/// Has the kind say `says` where failures are shown.
fn show(
    text: &str,
    fmt: &syn::ImplItemFn,
    kind: &str,
    says: &str,
    held: &[String],
    count: usize,
    edits: &mut Edits,
) -> Option<()> {
    let pattern = match held {
        _ if count == 0 => format!("Self::{kind}"),
        [] => format!("Self::{kind} {{ .. }}"),
        held if held.len() < count => format!("Self::{kind} {{ {}, .. }}", held.join(", ")),
        held => format!("Self::{kind} {{ {} }}", held.join(", ")),
    };
    let of_kind = |p: &Pat| matches!(p, Pat::Struct(s) if is_kind(&s.path, kind, "Error"));
    for arm in arms(fmt)? {
        let cases: Vec<&Pat> = match &arm.pat {
            Pat::Or(o) => o.cases.iter().collect(),
            one => vec![one],
        };
        let Some(own) = cases.iter().position(|p| of_kind(p)) else { continue };
        let body = &text[at(&*arm.body)];
        let shows = match body.replace(' ', "").as_str() {
            "f.write_str(message)" if !says.contains(['{', '}']) => format!("f.write_str({says})"),
            "f.write_str(message)" => format!("write!(f, {says})"),
            _ => {
                let whole = body.strip_prefix("write!(f, \"")?.strip_suffix("\")")?;
                let inner = says.strip_prefix('"')?.strip_suffix('"')?;
                if whole.matches('{').count() != 1 || !whole.contains("{message}") {
                    return None;
                }
                format!("write!(f, \"{}\")", whole.replace("{message}", inner))
            }
        };
        let new = format!("{pattern} => {shows}");
        if cases.len() == 1 {
            edits.instead(at(&arm.pat).start..at(&*arm.body).end, new);
            return Some(());
        }
        // The others stay together.
        let others: Vec<&str> =
            cases.iter().enumerate().filter(|(i, _)| *i != own).map(|(_, p)| &text[at(*p)]).collect();
        let start = at(&arm.pat);
        edits.instead(start.clone(), others.join(" | "));
        edits.put(start.start..start.start, format!("{new},\n"));
        return Some(());
    }
    None
}

/// Rewrites what takes failures of a kind apart and asks for the message.
struct Caught<'a, 'e, 't> {
    text: &'t str,
    kind: &'a str,
    of: &'a str,
    types: &'a Types,
    locals: &'a Locals<'a>,
    edits: &'e mut Edits<'t>,
    /// Whether the kind holds more than before, or nothing any more.
    more: bool,
    bare_kind: bool,
    found: bool,
    wrong: bool,
}

impl Caught<'_, '_, '_> {
    fn is_own(&self, p: &Pat) -> bool {
        matches!(p, Pat::Struct(s) if is_kind(&s.path, self.kind, self.of))
    }

    /// The part of a pattern that stands for a whole failure, if one can be of the kind.
    fn whole<'p>(&self, p: &'p Pat) -> Option<&'p Pat> {
        match p {
            _ if self.is_own(p) => Some(p),
            Pat::Or(o) if o.cases.iter().any(|c| self.is_own(c)) => Some(p),
            Pat::TupleStruct(t) if t.elems.len() == 1 => self.whole(&t.elems[0]),
            Pat::Paren(p) => self.whole(&p.pat),
            _ => None,
        }
    }

    /// What the pattern calls the message, if it asks for it, and the names of the rest.
    fn names<'p>(&self, p: &'p Pat) -> Option<(Option<String>, Vec<&'p Pat>)> {
        match p {
            Pat::Struct(s) => {
                let mut called = None;
                let mut rest = Vec::new();
                for f in &s.fields {
                    match &*f.pat {
                        Pat::Ident(n) if is_member(&f.member, "message") => {
                            called = Some(n.ident.to_string());
                        }
                        _ if is_member(&f.member, "message") => return None,
                        other => rest.push(other),
                    }
                }
                Some((called, rest))
            }
            Pat::TupleStruct(t) => match t.elems.iter().collect::<Vec<_>>()[..] {
                [Pat::Ident(n)] => Some((Some(n.ident.to_string()), Vec::new())),
                [Pat::Rest(_)] => Some((None, Vec::new())),
                _ => None,
            },
            _ => None,
        }
    }

    /// The pattern of the kind without the message.
    fn without(&self, p: &Pat) -> String {
        let Pat::Struct(s) = p else {
            let Pat::TupleStruct(t) = p else { return self.text[at(p)].to_string() };
            return format!("{}(..)", &self.text[at(&t.path)]);
        };
        let path = &self.text[at(&s.path)];
        if self.bare_kind && self.is_own(p) {
            return path.to_string();
        }
        let left = s.fields.iter().filter(|f| !is_member(&f.member, "message"));
        let mut list: Vec<&str> = left.map(|f| &self.text[at(f)]).collect();
        if s.rest.is_some() || self.more && self.is_own(p) || list.is_empty() || !self.is_own(p) {
            list.push("..");
        }
        format!("{path} {{ {} }}", list.join(", "))
    }

    /// Changes a pattern and the code that has its names. `of`: what is taken apart.
    fn change(
        &mut self,
        pat: &Pat,
        of: &Expr,
        code: &[&dyn ToTokens],
        look: &[&Expr],
        blocks: &[&syn::Block],
    ) {
        let Some(whole) = self.whole(pat) else {
            self.wrong |= self.somewhere(pat);
            return;
        };
        let cases: Vec<&Pat> = match whole {
            Pat::Or(o) => o.cases.iter().collect(),
            one => vec![one],
        };
        let mut all = cases.iter().map(|c| self.names(c));
        let Some(Some((called, rest))) = all.next() else { return self.wrong = true };
        // Several kinds have to have nothing but the message in common.
        if cases.len() > 1
            && !(rest.is_empty() && all.all(|n| n.is_some_and(|n| n.0 == called && n.1.is_empty())))
        {
            self.wrong = true;
            return;
        }
        let new: Vec<String> = cases.iter().map(|c| self.without(c)).collect();
        let new = new.join(" | ");
        self.found = true;
        let Some(called) = called else { return self.edits.instead(at(whole), new) };
        let mut used = HashSet::new();
        code.iter().for_each(|c| super::syntax::names_in(c.to_token_stream(), &mut used));
        let Some(name) = ["e", "error", "failure"].into_iter().find(|n| !used.contains(*n)) else {
            self.wrong = true;
            return;
        };
        let lent = match bare(of) {
            Expr::Reference(_) => true,
            e => matches!(self.types.of(e, self.locals), Some(syn::Type::Reference(_))),
        };
        let holds = if rest.is_empty() || lent { "" } else { "ref " };
        let new = if cases.len() > 1 { format!("({new})") } else { new };
        self.edits.instead(at(whole), format!("{holds}{name} @ {new}"));
        let mut says = Says { text: self.text, called: &called, name, lent, edits: self.edits, wrong: false };
        look.iter().for_each(|e| says.visit_expr(e));
        blocks.iter().for_each(|b| says.visit_block(b));
        self.wrong |= says.wrong;
    }

    /// Whether the kind is somewhere in the pattern.
    fn somewhere(&self, pat: &Pat) -> bool {
        struct Any<'c, 'a, 'e, 't>(&'c Caught<'a, 'e, 't>, bool);
        impl<'p> Visit<'p> for Any<'_, '_, '_, '_> {
            fn visit_pat(&mut self, p: &'p Pat) {
                if let Pat::Struct(s) = p
                    && self.0.is_own(p)
                {
                    self.1 |= s.fields.iter().any(|f| is_member(&f.member, "message")) || self.0.bare_kind;
                }
                visit::visit_pat(self, p);
            }
        }
        let mut any = Any(self, false);
        any.visit_pat(pat);
        any.1
    }
}

impl<'a> Visit<'a> for Caught<'_, '_, '_> {
    fn visit_expr(&mut self, e: &'a Expr) {
        match e {
            Expr::Match(m) => {
                for a in &m.arms {
                    let guard = a.guard.as_ref().map(|g| &*g.1);
                    let mut look: Vec<&Expr> = guard.into_iter().collect();
                    look.push(&a.body);
                    self.change(&a.pat, &m.expr, &[&a.pat, &a.body], &look, &[]);
                }
            }
            Expr::If(i) if matches!(&*i.cond, Expr::Let(_)) => {
                let Expr::Let(l) = &*i.cond else { unreachable!("checked") };
                self.change(&l.pat, &l.expr, &[&l.pat, &i.then_branch], &[], &[&i.then_branch]);
                self.visit_expr(&l.expr);
                self.visit_block(&i.then_branch);
                i.else_branch.iter().for_each(|(_, e)| self.visit_expr(e));
                return;
            }
            Expr::Let(l) => self.wrong |= self.somewhere(&l.pat),
            _ => {}
        }
        visit::visit_expr(self, e);
    }

    fn visit_local(&mut self, l: &'a syn::Local) {
        self.wrong |= self.somewhere(&l.pat);
        visit::visit_local(self, l);
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        if m.path.is_ident("matches") {
            let text = m.tokens.to_string();
            self.wrong |= text.contains(&format!("{} {{", self.kind)) && self.bare_kind;
        }
        arguments(m).into_iter().flatten().for_each(|e| self.visit_expr(e));
    }
}

/// Puts the failure in the place of its message.
struct Says<'a, 'e, 't> {
    text: &'t str,
    called: &'a str,
    name: &'a str,
    lent: bool,
    edits: &'e mut Edits<'t>,
    wrong: bool,
}

impl<'a> Visit<'a> for Says<'_, '_, '_> {
    fn visit_expr(&mut self, e: &'a Expr) {
        let shown = format!("{}.to_string()", self.name);
        match e {
            _ if is_name(e, self.called) => {
                let lent = if self.lent { "&" } else { "" };
                self.edits.instead(at(e), format!("{lent}{shown}"));
            }
            Expr::MethodCall(m) if is_name(&m.receiver, self.called) => {
                let same = ["to_string", "clone", "to_owned"].iter().any(|n| m.method == n);
                self.edits.instead(if same { at(e) } else { at(&*m.receiver) }, shown);
                m.args.iter().for_each(|a| self.visit_expr(a));
            }
            Expr::Reference(r) if is_name(&r.expr, self.called) => {
                self.edits.instead(at(e), format!("&{shown}"));
            }
            _ => visit::visit_expr(self, e),
        }
    }

    fn visit_field_value(&mut self, f: &'a syn::FieldValue) {
        if f.colon_token.is_none() && is_name(&f.expr, self.called) {
            self.edits.instead(at(f), format!("{}: {}.to_string()", self.called, self.name));
            return;
        }
        visit::visit_field_value(self, f);
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        let plain = plain_format(m);
        for a in arguments(m).into_iter().flatten() {
            if let Expr::Lit(syn::ExprLit { lit: Lit::Str(_), .. }) = a {
                let place = at(a);
                let code = &self.text[place.clone()];
                self.wrong |= code.contains(&format!("{{{}:", self.called));
                let new = code.replace(&format!("{{{}}}", self.called), &format!("{{{}}}", self.name));
                if new != code {
                    self.edits.put(place, new);
                }
            } else if plain && is_name(a, self.called) {
                self.edits.instead(at(a), self.name);
            } else {
                self.visit_expr(a);
            }
        }
    }
}

/// The program where a failure is made by the name of its kind, and not by a function that only does
/// that.
pub fn by_name(text: &str, refused: &HashSet<String>) -> Changed {
    let functions: Vec<String> =
        Errors::find(&*parsed(text)?)?.own.iter().map(|f| f.sig.ident.to_string()).collect();
    let mut now: Option<String> = None;
    let mut changed = HashSet::new();
    for f in functions {
        if let Some((new, more)) = made_by(now.as_deref().unwrap_or(text), &f, refused) {
            changed.extend(more);
            now = Some(new);
        }
    }
    Some((now?, changed))
}

fn made_by(text: &str, name: &str, refused: &HashSet<String>) -> Changed {
    let file = parsed(text)?;
    let errors = Errors::find(&file)?;
    let f = *errors.own.iter().find(|f| f.sig.ident == name)?;
    let [Stmt::Expr(makes, None)] = &f.block.stmts[..] else { return None };
    let mut params = Vec::new();
    for i in &f.sig.inputs {
        let FnArg::Typed(p) = i else { return None };
        let Pat::Ident(n) = &*p.pat else { return None };
        params.push(n.ident.to_string());
    }
    // What the kind gets, each by the name of its field if it has one.
    let gets: Vec<(Option<String>, &Expr)> = match makes {
        Expr::Struct(s) if s.rest.is_none() => {
            s.fields.iter().map(|f| (Some(f.member.to_token_stream().to_string()), &f.expr)).collect()
        }
        Expr::Call(c) => c.args.iter().map(|a| (None, a)).collect(),
        _ => return None,
    };
    let path = match makes {
        Expr::Struct(s) => &s.path,
        Expr::Call(c) => match &*c.func {
            Expr::Path(p) => &p.path,
            _ => return None,
        },
        _ => return None,
    };
    let kind = path.segments.last()?.ident.to_string();
    if !is_kind(path, &kind, "Error") || !errors.kinds.variants.iter().any(|v| v.ident == kind) {
        return None;
    }
    let ways: Option<Vec<(Option<&str>, Way)>> =
        gets.iter().map(|(field, e)| Some((field.as_deref(), Way::of(e, &params)?))).collect();
    let ways = ways?;
    let taken: Vec<&str> = ways.iter().filter_map(|(_, way)| way.param()).collect();
    if taken.len() != params.len() || params.iter().any(|p| !taken.contains(&p.as_str())) {
        return None;
    }
    let mut calls = Calls { name, of: String::new(), inside: 0, found: Vec::new(), nested: false };
    let mut changed = HashSet::from([format!("Error::{name}")]);
    for (of, _, sig, block) in all_functions(&file) {
        let before = calls.found.len();
        calls.of = of.clone();
        calls.visit_block(block);
        if calls.found.len() > before {
            changed.insert(format!("{of}::{}", sig.ident));
        }
    }
    // Something can have the function without a call.
    let named =
        text.matches(&format!("Error::{name}")).count() + text.matches(&format!("Self::{name}(")).count();
    let saves = ways.iter().any(|(_, way)| matches!(way, Way::Owned(_)));
    if calls.found.is_empty()
        || saves && calls.found.len() >= OFTEN
        || calls.nested
        || named != calls.found.len()
        || !changed.is_disjoint(refused)
    {
        return None;
    }
    let mut edits = Edits::new(text);
    for c in &calls.found {
        let args: HashMap<&str, &Expr> =
            params.iter().map(String::as_str).zip(c.args.iter().copied()).collect();
        let mut list = Vec::new();
        for (field, way) in &ways {
            let code = way.code(text, &args);
            list.push(match field {
                Some(f) if *f != code => format!("{f}: {code}"),
                _ => code,
            });
        }
        let of = if c.own { "Self" } else { "Error" };
        let list = list.join(", ");
        let braced = matches!(makes, Expr::Struct(_));
        let new = if braced { format!("{of}::{kind} {{ {list} }}") } else { format!("{of}::{kind}({list})") };
        edits.instead(c.at.clone(), new);
    }
    edits.without(at(f));
    Some((edits.rendered(&(0..text.len())), changed))
}

/// How a kind gets one of the parameters of the function that makes it.
enum Way {
    Whole(String),
    Owned(String),
    Boxed(String),
    /// The same for all.
    Fixed(String),
}

impl Way {
    fn of(e: &Expr, params: &[String]) -> Option<Way> {
        let param = |e: &Expr| params.iter().find(|p| is_name(e, p)).cloned();
        Some(match e {
            Expr::Path(p) => match param(e) {
                Some(p) => Way::Whole(p),
                None if p.path.is_ident("None") => Way::Fixed("None".into()),
                None => return None,
            },
            Expr::MethodCall(m) if m.method == "to_string" => Way::Owned(param(&m.receiver)?),
            Expr::Call(c) if c.func.to_token_stream().to_string() == "Box :: new" => {
                Way::Boxed(param(c.args.first()?)?)
            }
            _ => return None,
        })
    }

    fn param(&self) -> Option<&str> {
        match self {
            Way::Whole(p) | Way::Owned(p) | Way::Boxed(p) => Some(p),
            Way::Fixed(_) => None,
        }
    }

    fn code(&self, text: &str, args: &HashMap<&str, &Expr>) -> String {
        let code = |p: &String| text[at(args[p.as_str()])].to_string();
        match self {
            Way::Whole(p) => code(p),
            Way::Boxed(p) => format!("Box::new({})", code(p)),
            Way::Fixed(code) => code.clone(),
            Way::Owned(p) => match args[p.as_str()] {
                Expr::Reference(r) if matches!(&*r.expr, Expr::Macro(_)) => text[at(&*r.expr)].to_string(),
                e => {
                    let e = if let Expr::Reference(r) = e { &*r.expr } else { e };
                    let plain = matches!(
                        e,
                        Expr::Path(_)
                            | Expr::Field(_)
                            | Expr::Index(_)
                            | Expr::Lit(_)
                            | Expr::Call(_)
                            | Expr::MethodCall(_)
                            | Expr::Paren(_)
                    );
                    let code = &text[at(e)];
                    if plain { format!("{code}.to_string()") } else { format!("({code}).to_string()") }
                }
            },
        }
    }
}

/// A call of the function that makes a failure.
struct Call<'a> {
    at: At,
    args: Vec<&'a Expr>,
    /// Whether it says `Self`.
    own: bool,
}

struct Calls<'a, 'n> {
    name: &'n str,
    of: String,
    inside: usize,
    found: Vec<Call<'a>>,
    /// Whether one is in another.
    nested: bool,
}

impl<'a> Visit<'a> for Calls<'a, '_> {
    fn visit_expr(&mut self, e: &'a Expr) {
        if let Expr::Call(c) = e
            && let Expr::Path(p) = &*c.func
            && is_kind(&p.path, self.name, &self.of)
        {
            let own = p.path.segments[0].ident == "Self";
            self.nested |= self.inside > 0;
            self.found.push(Call { at: at(e), args: c.args.iter().collect(), own });
            self.inside += 1;
            visit::visit_expr(self, e);
            self.inside -= 1;
            return;
        }
        visit::visit_expr(self, e);
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        arguments(m).into_iter().flatten().for_each(|e| self.visit_expr(e));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = r#"use std::fmt::Write;
#[derive(Clone, Debug)]
enum Error {
Short { missing: i64, message: String },
Unknown(String),
}
impl Error {
fn message(&self) -> &str {
match self {
Self::Short { message, .. } | Self::Unknown(message) => message,
}
}
fn short(name: &str, missing: i64) -> Self {
let message = format!("{name} is short of {missing}");
Self::Short { missing, message }
}
}
impl Bank {
fn take(&mut self, amount: i64) -> Result<(), Error> {
let there = self.there;
if amount > there {
return Err(Error::short(&self.name, amount - there));
}
Ok(())
}
}
fn main() {
match take() {
Ok(()) => (),
Err(Error::Short { message, missing }) => println!("{message} ({missing})"),
Err(e) => println!("no: {}", e.message()),
}
if let Err(Error::Short { message, .. }) = take() { log(&message, message.len()); }
if let Err(e) = take() { log(e.message(), 1); }
}
"#;

    #[test]
    fn a_failure_says_what_it_holds() {
        let none = HashSet::new();
        let (text, changed) = shown(TEXT, &none).expect("it is asked for its message");
        assert_eq!(changed, HashSet::from(["::main".to_string()]));
        assert!(text.contains("Err(e) => println!(\"no: {}\", e),"), "{text}");
        assert!(text.contains("log(&e.to_string(), 1)"), "{text}");
        assert!(text.starts_with("use std::fmt::{self, Write};\n"), "{text}");
        let (text, _) = displayed(&text, &none).expect("its message is made of what it is given");
        assert!(text.contains("Short { missing: i64, name: String },"), "{text}");
        let shows = "Self::Short { name, missing } => write!(f, \"{name} is short of {missing}\"),\n\
                     Self::Unknown(message) => f.write_str(message),";
        assert!(text.contains(shows), "{text}");
        let caught = "Err(ref e @ Error::Short { missing, .. }) => println!(\"{e} ({missing})\"),";
        assert!(text.contains(caught), "{text}");
        let asked = "Err(e @ Error::Short { .. }) = take() { log(&e.to_string(), e.to_string().len()); }";
        assert!(text.contains(asked), "{text}");
        let (text, _) = by_name(&text, &none).expect("the function only makes it");
        assert!(!text.contains("fn short"), "{text}");
        let made = "Err(Error::Short { missing: amount - there, name: self.name.to_string() })";
        assert!(text.contains(made), "{text}");
    }

    #[test]
    fn a_failure_with_a_part_that_it_words_itself_stays() {
        let none = HashSet::new();
        let text = TEXT.replace("{name} is", "{} is").replace("{missing}\")", "{missing}\", name.trim())");
        assert!(displayed(&shown(&text, &none).expect("it is asked").0, &none).is_none());
        // Where rustc does not take what becomes of a function, nothing changes.
        let main = HashSet::from(["::main".to_string()]);
        assert!(shown(TEXT, &main).is_none());
    }
}
