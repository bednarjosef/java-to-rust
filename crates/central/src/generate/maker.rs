//! What a program shares is made by a function of its own, where the code of `main` first makes it with
//! nothing in it and then has a method fill it in, or where making it takes long.

use super::edits::{At, at};
use super::snake;
use super::syntax::{is_name, names_in};
use hashbrown::{HashMap, HashSet};
use proc_macro2::{TokenStream, TokenTree};
use syn::visit::{self, Visit};
use syn::{Expr, Stmt};

/// The method that fills in what is shared, where it is called, and what stands there.
struct Filled<'a> {
    of: String,
    /// What `main` calls it.
    name: String,
    /// The statement that makes it, and the values that it has at first.
    made: At,
    empty: &'a syn::ExprStruct,
    /// The call: all of the statement, the method and its arguments.
    call: &'a syn::ExprMethodCall,
    statement: At,
}

/// The program with a function that makes what it shares. `fold`: what the function begins with goes
/// into the new object right away.
pub fn made(text: &str, fold: bool) -> Option<String> {
    let file = syn::parse_file(text).ok()?;
    let main = file.items.iter().find_map(|i| match i {
        syn::Item::Fn(f) if f.sig.ident == "main" => Some(f),
        _ => None,
    })?;
    let (made, name, empty) = empty(&main.block)?;
    let filled = filled(&main.block, made, name, empty);
    let of = empty.path.get_ident()?.to_string();
    let functions = file.items.iter().filter_map(|i| match i {
        syn::Item::Impl(i) if i.trait_.is_none() && named_type(&i.self_ty, &of) => Some(&i.items),
        _ => None,
    });
    let methods: Vec<&syn::ImplItemFn> = functions
        .flatten()
        .filter_map(|i| match i {
            syn::ImplItem::Fn(f) => Some(f),
            _ => None,
        })
        .collect();
    let Some(filled) = filled else {
        if !fold {
            return None;
        }
        let new = methods.iter().all(|f| f.sig.ident != "new");
        let apart = if new { long(text, &file, main, made, name, empty) } else { None };
        return apart.or_else(|| begun(text, &main.block, made, name, empty));
    };
    if methods.iter().any(|f| f.sig.ident == "new") {
        return None;
    }
    let f = methods.iter().find(|f| f.sig.ident == filled.call.method)?;
    let tokens: TokenStream = text.parse().ok()?;
    let mut times = 0;
    words(tokens, &mut |_, word| times += usize::from(filled.call.method == word));
    let mut returns = Returns(false);
    returns.visit_block(&f.block);
    if times != 2 || returns.0 || f.sig.receiver().is_none_or(|r| r.reference.is_none()) {
        return None;
    }
    let fails = match &f.sig.output {
        syn::ReturnType::Default => None,
        syn::ReturnType::Type(_, t) => {
            let shown = &text[at(&**t)];
            let error = shown.strip_prefix("Result<(), ")?.strip_suffix('>')?;
            Some(error)
        }
    };
    let new = written(text, f, &filled, fails, fold)?;
    let mut edits = vec![(at(*f), new), (filled.made.clone(), String::new())];
    let call = &text[filled.statement.clone()];
    let method = at(&filled.call.method).end - filled.statement.start;
    let rest = &call[method..];
    let (binding, others) = held(text, main, &filled.name, filled.statement.end);
    edits.push((filled.statement.clone(), format!("{binding}{}::new{rest}", filled.of)));
    edits.extend(others);
    edits.sort_by_key(|(at, _)| at.start);
    let (mut out, mut from) = (String::new(), 0);
    for (at, new) in edits {
        out.push_str(&text[from..at.start]);
        out.push_str(&new);
        from = at.end;
    }
    out.push_str(&text[from..]);
    Some(out)
}

/// Finds the statement that makes what is shared, with nothing in it.
fn empty(main: &syn::Block) -> Option<(usize, &syn::Ident, &syn::ExprStruct)> {
    main.stmts.iter().enumerate().find_map(|(i, s)| {
        let Stmt::Local(l) = s else { return None };
        let syn::Pat::Ident(name) = &l.pat else { return None };
        let value = match &*l.init.as_ref()?.expr {
            Expr::Reference(r) => &*r.expr,
            e => e,
        };
        let Expr::Struct(empty) = value else { return None };
        empty.rest.is_none().then_some((i, &name.ident, empty))
    })
}

/// How many fields a struct has whose making is a function of its own, or how many statements more it
/// takes to give them their values.
const LONG: usize = 12;

/// The program with a function for making what is shared, where that takes many lines: the struct, and
/// the statements after it that give its fields their first values, as long as they need nothing else.
fn long(
    text: &str,
    file: &syn::File,
    main: &syn::ItemFn,
    made: usize,
    name: &syn::Ident,
    empty: &syn::ExprStruct,
) -> Option<String> {
    let name = name.to_string();
    let stmts = &main.block.stmts;
    let mut others = HashSet::new();
    let mut end = made + 1;
    struct Names(HashSet<String>);
    impl<'a> Visit<'a> for Names {
        fn visit_pat_ident(&mut self, p: &'a syn::PatIdent) {
            self.0.insert(p.ident.to_string());
        }
    }
    let locals = |s: &Stmt| {
        let mut names = Names(HashSet::new());
        if let Stmt::Local(l) = s {
            names.visit_pat(&l.pat);
        }
        names.0
    };
    stmts[..made].iter().for_each(|s| others.extend(locals(s)));
    if !words_in(empty).is_disjoint(&others) {
        return None;
    }
    for (i, s) in stmts.iter().enumerate().skip(made + 1) {
        let mut leaves = Leaves(false);
        leaves.visit_stmt(s);
        let words = words_in(s);
        if !words.contains(&name) || !words.is_disjoint(&others) || leaves.0 || matches!(s, Stmt::Local(_)) {
            break;
        }
        if given(s, &name).is_some() {
            end = i + 1;
        }
    }
    if values_in(empty) + end - made <= LONG {
        return None;
    }
    let first = First::of(text, &stmts[made + 1..end], &name, &changing(&main.block));
    let literal = format!("Self {{ {} }}", first.fields(text, empty)?);
    let of = &text[at(&empty.path)];
    let left = end - first.rest.len();
    let body = if left == end {
        literal
    } else {
        let all = snake(of);
        let short = all.rsplit('_').next().unwrap_or(&all).to_string();
        let known = words_in(&main.block);
        let free = |n: &String| !known.contains(n) && !super::named::is_keyword(n);
        let own = [short, all].into_iter().find(|n| *n == name || free(n)).unwrap_or(name.clone());
        let code = &text[at(&stmts[left]).start..at(&stmts[end - 1]).end];
        let mut uses = Uses { name: &name, lent: Vec::new(), direct: 0 };
        stmts[left..end].iter().for_each(|s| uses.visit_stmt(s));
        let start = at(&stmts[left]).start;
        let (mut out, mut from) = (String::new(), 0);
        let mut named = 0;
        words(code.parse().ok()?, &mut |place, word| {
            if word == name {
                named += 1;
                out.push_str(&code[from..place.start]);
                if uses.lent.iter().any(|l| l.start == start + place.start) {
                    out.push_str("&mut ");
                }
                out.push_str(&own);
                from = place.end;
            }
        });
        if named != uses.direct + uses.lent.len() {
            return None;
        }
        out.push_str(&code[from..]);
        format!("let mut {own} = {literal};\n{}{out}\n{own}", first.before)
    };
    let new = format!("fn new() -> Self {{\n{body}\n}}\n");
    // With the type's other functions, or after the type.
    let own = file.items.iter().find_map(|i| match i {
        syn::Item::Impl(i) if i.trait_.is_none() && named_type(&i.self_ty, of) => {
            Some((i.brace_token.span.open().byte_range().end, format!("\n{new}\n")))
        }
        _ => None,
    });
    let after = file.items.iter().find_map(|i| match i {
        syn::Item::Struct(s) if s.ident == of => Some((at(s).end, format!("\n\nimpl {of} {{\n{new}}}"))),
        _ => None,
    });
    let (place, new) = own.or(after)?;
    let whole = at(&stmts[made]).start..at(&stmts[end - 1]).end;
    if place > whole.start {
        return None;
    }
    let (binding, others) = held(text, main, &name, whole.end);
    let mut out = format!("{}{new}{}", &text[..place], &text[place..whole.start]);
    out.push_str(&format!("{binding}{of}::new();"));
    let mut from = whole.end;
    for (place, with) in others {
        out.push_str(&text[from..place.start]);
        out.push_str(&with);
        from = place.end;
    }
    out.push_str(&text[from..]);
    Some(out)
}

/// Whether the code leaves the function around it, or shows something.
struct Leaves(bool);

impl<'a> Visit<'a> for Leaves {
    fn visit_expr_try(&mut self, _: &'a syn::ExprTry) {
        self.0 = true;
    }

    fn visit_expr_return(&mut self, _: &'a syn::ExprReturn) {
        self.0 = true;
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        self.0 |= ["print", "println", "eprint", "eprintln"].iter().any(|n| m.path.is_ident(n));
    }
}

/// The program whose `main` makes what is shared with what it gives it right after that.
fn begun(
    text: &str,
    main: &syn::Block,
    made: usize,
    name: &syn::Ident,
    empty: &syn::ExprStruct,
) -> Option<String> {
    let start = First::of(text, &main.stmts[made + 1..], &name.to_string(), &changing(main));
    if start.values.is_empty() {
        return None;
    }
    let statement = at(&main.stmts[made]);
    let literal = at(empty);
    let binding = &text[statement.start..literal.start];
    let of = &text[at(&empty.path)];
    let end = start.rest.first().map_or(at(main).end - 1, |s| at(s).start);
    let made = format!("{}{binding}{of} {{ {} }};\n", start.before, start.fields(text, empty)?);
    Some(format!("{}{made}{}", &text[..statement.start], &text[end..]))
}

/// What statements give an object that has just been made.
struct First<'a> {
    /// The statements that have nothing to do with it.
    before: String,
    values: HashMap<String, String>,
    rest: &'a [Stmt],
}

impl<'a> First<'a> {
    /// `changing`: the names that can get another value.
    fn of(text: &str, mut stmts: &'a [Stmt], name: &str, changing: &HashSet<String>) -> First<'a> {
        let mut before = String::new();
        let mut values: HashMap<String, String> = HashMap::new();
        while let [s, rest @ ..] = stmts {
            if !words_in(s).contains(name) {
                // The last value is what the function gives.
                if rest.is_empty() {
                    break;
                }
                before.push_str(&text[at(s)]);
                before.push('\n');
            } else if let Some((field, value)) = given(s, name)
                && let words = words_in(value)
                && !words.contains(name)
                && words.is_disjoint(changing)
                && !values.keys().any(|k| within(k, &field) || within(&field, k))
            {
                values.insert(field, text[at(value)].to_string());
            } else {
                break;
            }
            stmts = rest;
        }
        First { before, values, rest: stmts }
    }

    fn fields(&self, text: &str, empty: &syn::ExprStruct) -> Option<String> {
        self.fields_of(text, empty, "")
    }

    /// The fields of the part `of`, or of all.
    fn fields_of(&self, text: &str, empty: &syn::ExprStruct, of: &str) -> Option<String> {
        let one = |field: &syn::FieldValue| {
            let syn::Member::Named(n) = &field.member else { return None };
            let n = n.to_string();
            let start = format!("{of}{n}.");
            if self.values.keys().any(|k| k.starts_with(&start)) {
                let Expr::Struct(part) = &field.expr else { return None };
                let fields = self.fields_of(text, part, &start)?;
                return Some(format!("{n}: {} {{ {fields} }}", &text[at(&part.path)]));
            }
            let value = self.values.get(&format!("{of}{n}")).map_or(&text[at(&field.expr)], String::as_str);
            Some(if value == n { n } else { format!("{n}: {value}") })
        };
        Some(empty.fields.iter().map(one).collect::<Option<Vec<_>>>()?.join(", "))
    }
}

/// Whether the one place is the other, or in it.
fn within(place: &str, other: &str) -> bool {
    place.strip_prefix(other).is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
}

/// How many values there are to an object and its parts.
fn values_in(made: &syn::ExprStruct) -> usize {
    let in_field = |f: &syn::FieldValue| match &f.expr {
        Expr::Struct(part) => values_in(part),
        _ => 1,
    };
    made.fields.iter().map(in_field).sum()
}

fn words_in(node: &impl quote::ToTokens) -> HashSet<String> {
    let mut words = HashSet::new();
    names_in(node.to_token_stream(), &mut words);
    words
}

/// Finds the method that fills in what is shared, before anything else is done with it.
fn filled<'a>(
    main: &'a syn::Block,
    i: usize,
    name: &syn::Ident,
    empty: &'a syn::ExprStruct,
) -> Option<Filled<'a>> {
    let name = name.to_string();
    let next = main.stmts[i + 1..].iter().find(|s| words_in(*s).contains(&name))?;
    let Stmt::Expr(e, Some(_)) = next else { return None };
    let mut inner = e;
    while let Expr::MethodCall(c) = inner {
        if is_name(&c.receiver, &name) {
            // What was its constructor, or its static code. Any other method does something with it.
            let begins = ["init", "prepare"].iter().any(|w| c.method.to_string().starts_with(w));
            return (begins && !words_in(&c.args).contains(&name)).then(|| Filled {
                of: empty.path.get_ident().map(ToString::to_string).unwrap_or_default(),
                name: name.clone(),
                made: at(&main.stmts[i]),
                empty,
                call: c,
                statement: at(next),
            });
        }
        inner = match &c.method {
            m if m == "unwrap" || m == "expect" => &c.receiver,
            _ => return None,
        };
    }
    None
}

/// How `main` holds the object that it has from there on, and what it writes in places that take it as a loan.
fn held(text: &str, main: &syn::ItemFn, name: &str, from: usize) -> (String, Vec<(At, String)>) {
    let mut uses = Uses { name, lent: Vec::new(), direct: 0 };
    let after = |s: &&Stmt| at(*s).start >= from;
    main.block.stmts.iter().filter(after).for_each(|s| uses.visit_stmt(s));
    let mut all = 0;
    let after = &text[from..at(&main.block).end - 1];
    if let Ok(tokens) = after.parse::<TokenStream>() {
        words(tokens, &mut |_, word| all += usize::from(word == name));
    }
    if uses.direct + uses.lent.len() == all {
        let lent = uses.lent.into_iter().map(|at| (at, format!("&mut {name}"))).collect();
        return (format!("let mut {name} = "), lent);
    }
    (format!("let {name} = &mut "), Vec::new())
}

/// Where the code names the object: to get at what it has, or to lend it.
struct Uses<'a> {
    name: &'a str,
    lent: Vec<At>,
    direct: usize,
}

impl<'a> Visit<'a> for Uses<'_> {
    fn visit_expr(&mut self, e: &'a Expr) {
        match e {
            Expr::Field(f) if is_name(&f.base, self.name) => self.direct += 1,
            Expr::MethodCall(c) if is_name(&c.receiver, self.name) => {
                self.direct += 1;
                c.args.iter().for_each(|a| self.visit_expr(a));
            }
            e if is_name(e, self.name) => self.lent.push(at(e)),
            e => visit::visit_expr(self, e),
        }
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        for a in super::syntax::arguments(m).into_iter().flatten() {
            // What a text is made of only reads it.
            let mut inner = Uses { name: self.name, lent: Vec::new(), direct: 0 };
            inner.visit_expr(a);
            self.direct += inner.direct;
        }
    }
}

/// Whether the function ends anywhere but at its end.
struct Returns(bool);

impl<'a> Visit<'a> for Returns {
    fn visit_expr_return(&mut self, _: &'a syn::ExprReturn) {
        self.0 = true;
    }

    fn visit_expr_closure(&mut self, _: &'a syn::ExprClosure) {}
}

/// The function that makes the object, out of the one that fills it in.
fn written(
    text: &str,
    f: &syn::ImplItemFn,
    filled: &Filled,
    fails: Option<&str>,
    fold: bool,
) -> Option<String> {
    let known = words_in(f);
    let all = snake(&filled.of);
    let last = all.rsplit('_').next().unwrap_or(&all).to_string();
    let free = |n: &String| !known.contains(n) && !super::named::is_keyword(n);
    let name = [last, all, "made".to_string()].into_iter().find(free)?;
    let start = if fold {
        First::of(text, &f.block.stmts, "self", &changing(f))
    } else {
        First { before: String::new(), values: HashMap::new(), rest: &f.block.stmts }
    };
    let literal = format!("Self {{ {} }}", start.fields(text, filled.empty)?);
    let params: Vec<&str> =
        f.sig.inputs.iter().filter(|a| matches!(a, syn::FnArg::Typed(_))).map(|a| &text[at(a)]).collect();
    let mut left = String::new();
    if let Some(s) = start.rest.first() {
        let all = at(s).start..at(&f.block).end - 1;
        left = text[all].trim_end().to_string();
    }
    if fails.is_some() {
        left = left.strip_suffix("Ok(())")?.trim_end().to_string();
    }
    let given = |value: &str| if fails.is_some() { format!("Ok({value})") } else { value.to_string() };
    let rest = if left.is_empty() {
        given(&literal)
    } else {
        // It has a name in its own function.
        let tokens: TokenStream = left.parse().ok()?;
        let (mut out, mut from) = (String::new(), 0);
        words(tokens, &mut |at, word| {
            if word == "self" {
                out.push_str(&left[from..at.start]);
                out.push_str(&name);
                from = at.end;
            }
        });
        out.push_str(&left[from..]);
        let end = if out.ends_with([';', '}']) { "" } else { ";" };
        format!("let mut {name} = {literal};\n{out}{end}\n{}", given(&name))
    };
    let result = fails.map_or_else(|| "Self".to_string(), |e| format!("Result<Self, {e}>"));
    Some(format!("fn new({}) -> {result} {{\n{}{rest}\n}}", params.join(", "), start.before))
}

/// The field of the object that the statement gives a value, `clock.minute` for one of a part of it,
/// and the value.
fn given<'a>(s: &'a Stmt, name: &str) -> Option<(String, &'a Expr)> {
    let Stmt::Expr(Expr::Assign(a), Some(_)) = s else { return None };
    let Expr::Field(f) = &*a.left else { return None };
    let syn::Member::Named(n) = &f.member else { return None };
    if let Expr::Field(part) = &*f.base
        && is_name(&part.base, name)
        && let syn::Member::Named(of) = &part.member
    {
        return Some((format!("{of}.{n}"), &*a.right));
    }
    is_name(&f.base, name).then(|| (n.to_string(), &*a.right))
}

/// The names in the code that can get another value.
fn changing(code: &impl quote::ToTokens) -> HashSet<String> {
    let mut out = HashSet::new();
    let mut after = |tokens: TokenStream| {
        let mut last = false;
        words(tokens, &mut |_, word| {
            if last {
                out.insert(word.to_string());
            }
            last = word == "mut";
        });
    };
    after(code.to_token_stream());
    out
}

fn named_type(t: &syn::Type, name: &str) -> bool {
    matches!(t, syn::Type::Path(p) if p.path.is_ident(name))
}

fn words(tokens: TokenStream, f: &mut impl FnMut(At, &str)) {
    for t in tokens {
        match t {
            TokenTree::Ident(i) => f(i.span().byte_range(), &i.to_string()),
            TokenTree::Group(g) => words(g.stream(), f),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "struct Game {\nwidth: i32,\nnow: i32,\nlog: Vec<i32>,\n}\n\nimpl Game {\n\
                        fn init_game(&mut self, width: i32) {\nself.width = width;\nself.add(3);\n}\n\n\
                        fn add(&mut self, n: i32) {\nself.log.push(n + self.now);\n}\n}\n\n\
                        fn main() {\nlet state = &mut Game { width: 0, now: 0, log: Vec::new() };\n\
                        let n = 3;\nstate.init_game(n);\nstate.add(4);\nshow(state);\n}\n";

    #[test]
    fn what_a_method_fills_in_is_made_by_a_function() {
        let out = made(TEXT, true).expect("it is filled in");
        assert!(out.contains(
            "fn new(width: i32) -> Self {\nlet mut game = Self { width, now: 0, log: Vec::new() };\n\
             game.add(3);\ngame\n}"
        ));
        assert!(
            out.contains("let n = 3;\nlet mut state = Game::new(n);\nstate.add(4);\nshow(&mut state);\n")
        );
        assert_eq!(made(&TEXT.replace("init_game", "run"), true), None);
    }
}
