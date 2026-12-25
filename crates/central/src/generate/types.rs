//! What is known of the types in a program's text, without the compiler: of its fields, of what its
//! functions give, and so of most of its expressions.

use super::edits::at;
use super::syntax::{all_functions, type_name};
use std::collections::HashMap;
use syn::Expr;

pub struct Types {
    /// By the struct, or the variant, and the field.
    fields: HashMap<(String, String), String>,
    /// By the type whose `impl` it is in, and the name.
    gives: HashMap<(String, String), String>,
}

/// The types of the names at a place.
pub type Scope = HashMap<String, String>;

/// A type without its borrow.
pub fn bare_type(ty: &str) -> &str {
    let mut ty = ty.trim();
    while let Some(rest) = ty.strip_prefix('&') {
        ty = rest.trim_start();
        if let Some(rest) = ty.strip_prefix('\'') {
            ty = rest.trim_start_matches(|c: char| c.is_alphanumeric() || c == '_').trim_start();
        }
        ty = ty.strip_prefix("mut ").unwrap_or(ty).trim_start();
    }
    ty
}

/// What an `Option`, a `Vec` or a `Box` has in it.
pub fn inside(ty: &str) -> Option<&str> {
    let ty = bare_type(ty);
    if let Some(inside) = ty.strip_prefix('[').and_then(|t| t.strip_suffix(']')) {
        return Some(inside.rsplit_once(';').map_or(inside, |(of, _)| of).trim());
    }
    let (of, rest) = ty.split_once('<')?;
    let inside = rest.strip_suffix('>')?;
    matches!(of, "Option" | "Vec" | "Box" | "VecDeque" | "Result")
        .then(|| if of == "Result" { inside.split(',').next().unwrap_or(inside) } else { inside }.trim())
}

/// Whether a type names another in it.
pub fn has_name(ty: &str, name: &str) -> bool {
    ty.split(|c: char| !c.is_alphanumeric() && c != '_').any(|w| w == name)
}

impl Types {
    pub fn new(text: &str, file: &syn::File) -> Types {
        let of = |ty: &syn::Type| text[at(ty)].split_whitespace().collect::<Vec<_>>().join(" ");
        let mut fields = HashMap::new();
        for (holder, all) in super::syntax::all_fields(file) {
            for (i, f) in all.iter().enumerate() {
                let name = f.ident.as_ref().map_or_else(|| i.to_string(), ToString::to_string);
                fields.insert((holder.clone(), name), of(&f.ty));
            }
        }
        let mut gives = HashMap::new();
        for (holder, _, sig, _) in all_functions(file) {
            if let syn::ReturnType::Type(_, ty) = &sig.output {
                let given = of(ty);
                let given = if given == "Self" { holder.clone() } else { given };
                gives.insert((holder, sig.ident.to_string()), given);
            }
        }
        Types { fields, gives }
    }

    pub fn field(&self, of: &str, name: &str) -> Option<&String> {
        self.fields.get(&(bare_type(of).to_string(), name.to_string()))
    }

    pub fn of(&self, e: &Expr, scope: &Scope) -> Option<String> {
        let own = |holder: &str, name: &syn::Ident| {
            self.gives.get(&(holder.to_string(), name.to_string())).cloned()
        };
        match e {
            Expr::Path(p) => {
                let name = p.path.get_ident()?.to_string();
                scope.get(&name).cloned()
            }
            Expr::Paren(p) => self.of(&p.expr, scope),
            Expr::Reference(r) => self.of(&r.expr, scope),
            Expr::Unary(u) if matches!(u.op, syn::UnOp::Deref(_)) => self.of(&u.expr, scope),
            Expr::Try(t) => inside(&self.of(&t.expr, scope)?).map(str::to_string),
            Expr::Index(i) => inside(&self.of(&i.expr, scope)?).map(str::to_string),
            Expr::Field(f) => {
                let of = self.of(&f.base, scope)?;
                let name = match &f.member {
                    syn::Member::Named(n) => n.to_string(),
                    syn::Member::Unnamed(i) => i.index.to_string(),
                };
                self.field(&of, &name).cloned()
            }
            Expr::Struct(s) => s.path.segments.last().map(|s| s.ident.to_string()),
            Expr::Call(c) => {
                let Expr::Path(p) = &*c.func else { return None };
                let names: Vec<&syn::Ident> = p.path.segments.iter().map(|s| &s.ident).collect();
                match names[..] {
                    [name] if name == "Some" => Some(format!("Option<{}>", self.of(c.args.first()?, scope)?)),
                    [name] => own("", name),
                    [of, name] if of == "Self" => own(bare_type(scope.get("self")?), name),
                    [of, name] => own(&of.to_string(), name),
                    _ => None,
                }
            }
            Expr::MethodCall(c) => {
                let of = self.of(&c.receiver, scope)?;
                let method = c.method.to_string();
                match method.as_str() {
                    "clone" | "borrow" | "as_ref" | "as_mut" | "as_deref" | "take" | "copied" | "cloned" => {
                        Some(of)
                    }
                    "unwrap" | "expect" | "unwrap_or" | "unwrap_or_default" => {
                        inside(&of).map(str::to_string)
                    }
                    "pop" | "last" | "first" | "get" | "pop_front" | "pop_back" | "front" | "back" => {
                        let own = own(bare_type(&of), &c.method);
                        own.or_else(|| Some(format!("Option<{}>", inside(&of)?)))
                    }
                    _ => own(bare_type(&of), &c.method),
                }
            }
            _ => None,
        }
    }

    /// The names that a pattern gives to the parts of something of a type.
    pub fn bind(&self, pat: &syn::Pat, ty: Option<&str>, scope: &mut Scope) {
        match pat {
            syn::Pat::Ident(p) => {
                match ty {
                    Some(ty) => scope.insert(p.ident.to_string(), ty.to_string()),
                    None => scope.remove(&p.ident.to_string()),
                };
            }
            syn::Pat::Type(t) => self.bind(&t.pat, ty, scope),
            syn::Pat::Reference(r) => self.bind(&r.pat, ty, scope),
            syn::Pat::Paren(p) => self.bind(&p.pat, ty, scope),
            syn::Pat::TupleStruct(t) => {
                let wraps = t.path.is_ident("Some") || t.path.is_ident("Ok");
                let of = ty.and_then(inside).filter(|_| wraps);
                t.elems.iter().for_each(|p| self.bind(p, of, scope));
            }
            syn::Pat::Struct(s) => {
                let names: Vec<String> = s.path.segments.iter().map(|s| s.ident.to_string()).collect();
                for f in &s.fields {
                    let syn::Member::Named(name) = &f.member else { continue };
                    let ty = self.fields.get(&(names.join("::"), name.to_string()));
                    self.bind(&f.pat, ty.map(String::as_str), scope);
                }
            }
            syn::Pat::Tuple(t) => {
                let parts = ty.map(bare_type).and_then(|t| t.strip_prefix('(')?.strip_suffix(')'));
                let parts: Vec<&str> =
                    parts.map(|p| p.split(',').map(str::trim).collect()).unwrap_or_default();
                let known = parts.len() == t.elems.len();
                for (i, p) in t.elems.iter().enumerate() {
                    self.bind(p, parts.get(i).copied().filter(|_| known), scope);
                }
            }
            syn::Pat::Or(o) => o.cases.iter().for_each(|p| self.bind(p, None, scope)),
            syn::Pat::Slice(s) => s.elems.iter().for_each(|p| self.bind(p, None, scope)),
            _ => {}
        }
    }

    /// The names of a function's parameters.
    pub fn parameters(&self, text: &str, of: &str, sig: &syn::Signature) -> Scope {
        let mut scope = Scope::new();
        for p in &sig.inputs {
            match p {
                syn::FnArg::Receiver(_) => _ = scope.insert("self".to_string(), of.to_string()),
                syn::FnArg::Typed(t) => {
                    let ty = &text[at(&*t.ty)];
                    let ty = if type_name(&t.ty).is_some_and(|n| n == "Self") { of } else { ty };
                    self.bind(&t.pat, Some(ty), &mut scope);
                }
            }
        }
        scope
    }
}
