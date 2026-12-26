//! Failures as values: one `Error` with a kind for each exception that the program makes or tells
//! apart. Only a failure that something catches is one; any other is a panic where it happens.

use super::expr::*;
use super::text::Piece;
use super::*;
use crate::plan::Raised;

/// What a failure that happens here becomes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fate {
    /// An `Err`, on its way to what catches it.
    Value,
    /// A panic that carries it to a guard, which makes an `Err` of it again.
    Carried,
    /// Left as Rust has it: the guard knows its panic by what it says.
    Bare,
    /// The end of the program: nothing sees it.
    End,
}

/// The exceptions whose message, or whose name, the program asks for.
pub fn told(p: &Closed) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let exception = |e: &Expr| match &e.ty {
        Type::Class(c, _) if p.classes.get(c).is_some_and(|c| c.kind == ClassKind::Exception) => {
            Some(c.clone())
        }
        _ => None,
    };
    for m in p.methods.values() {
        let see = &mut |e: &Expr| match &e.kind {
            ExprKind::Op(name, args) if name != "exc.print" => out.extend(args.iter().filter_map(exception)),
            ExprKind::Concat(args) | ExprKind::New { args, .. } => {
                out.extend(args.iter().filter_map(exception))
            }
            _ => {}
        };
        walk(m.body.as_deref().unwrap_or_default(), see, &mut |_| {});
    }
    out
}

impl Gen<'_> {
    // ---- where failures go

    /// What the code here fails as a part of: the method, or the functions of one kind.
    pub fn failing(&self) -> MethodKey {
        match self.function.filter(|node| self.f.called.contains(node)) {
            Some(node) => crate::failures::functions_of(node),
            None => self.group.clone(),
        }
    }

    /// Whether functions of the kind give a `Result`.
    pub fn function_fails(&self, node: u32) -> bool {
        self.f.called.contains(&node) && self.failures.fails.contains(&crate::failures::functions_of(node))
    }

    pub fn failure_class(&self, kind: &str) -> String {
        self.p.failures.get(kind).cloned().unwrap_or_else(|| kind.to_string())
    }

    /// Whether the program can see what a failure of the class says.
    pub fn is_told(&self, class: &str) -> bool {
        self.told.iter().any(|t| self.p.extends(class, t) || self.p.extends(t, class))
    }

    /// Everything that is caught around here, and whether a jump or a `?` reaches the handler.
    pub fn catches(&self) -> (BTreeSet<String>, BTreeSet<String>, bool, bool) {
        let (mut near, mut all) = (BTreeSet::new(), BTreeSet::new());
        let (mut function, mut handler) = (false, false);
        for a in self.around.iter().rev() {
            match a {
                Around::Closure { catches, .. } => {
                    if !function {
                        handler = true;
                        near.extend(catches.iter().cloned());
                    }
                    all.extend(catches.iter().cloned());
                }
                Around::Function => function = true,
                _ => {}
            }
        }
        all.extend(self.failures.observed.get(&self.failing()).into_iter().flatten().cloned());
        if function {
            let any = self.failures.observed.get(&crate::failures::functions());
            all.extend(any.into_iter().flatten().cloned());
        }
        (near, all, function, handler)
    }

    /// Whether something around takes this failure of the machine here.
    pub fn caught_here(&self, kind: &str) -> bool {
        let all = self.catches().1;
        self.p
            .failures
            .get(kind)
            .is_none_or(|class| self.failures.takes(self.p, &self.failing(), class, &all))
    }

    /// What the failure of a cast becomes here. It is tested before the object is taken for one of
    /// the other class.
    pub fn cast_fate(&self) -> Fate {
        let fate = self.fate(&self.failure_class("Cast"), false);
        if self.caught_here("Cast") { fate } else { Fate::End }
    }

    /// What a failure of this class becomes here. `machine`: one that Rust has as a panic.
    pub fn fate(&self, class: &str, machine: bool) -> Fate {
        if let Some(e) = self.doing.last() {
            self.chosen.borrow_mut().insert((*e, class.to_string()));
        }
        let (near, all, function, handler) = self.catches();
        let seen = crate::failures::observes(self.p, class, &all);
        if !seen && !machine && self.fails_here() && self.failures.hands_on(self.p, &self.failing(), class) {
            return Fate::Value;
        }
        if !seen {
            Fate::End
        } else if machine && !self.failures.tested.contains(&self.failing()) {
            if self.failures.sees(self.p, &self.failing(), class, &all) { Fate::Bare } else { Fate::End }
        } else if function {
            if crate::failures::observes(self.p, class, &near) { Fate::Value } else { Fate::Carried }
        } else if handler || self.fails_here() {
            Fate::Value
        } else {
            Fate::Carried
        }
    }

    /// Nothing in `e` can fail where it is, by how the code around it is written.
    pub fn surely(&self, e: &Expr) {
        let mut ids = HashSet::new();
        walk_expr(e, &mut |e| _ = ids.insert(e.id), &mut |_| {});
        let sites = self.failures.seen.iter().filter(|s| ids.contains(&s.expr));
        self.chosen.borrow_mut().extend(sites.map(|s| (s.expr, s.class.clone())));
    }

    /// Refuses what fails with a panic of Rust's, or not at all, where the program catches the
    /// failure: every such operation has to have been written in a form that hands it on.
    pub fn gate(&mut self) {
        let chosen = self.chosen.borrow();
        let left: BTreeSet<Place> = self
            .failures
            .seen
            .iter()
            .filter(|s| self.begun.contains(&s.method) && !chosen.contains(&(s.expr, s.class.clone())))
            .map(|s| {
                let class = s.class.rsplit('.').next().unwrap_or(&s.class);
                let what =
                    format!("a failure that is caught ({class}), of an operation that has no form for it");
                let text = format!("{}: {what}", self.p.place_in(&s.method, s.line));
                Place { text, what, methods: vec![s.method.clone()], line: s.line, records: Vec::new() }
            })
            .collect();
        drop(chosen);
        self.errors.extend(left);
    }

    /// What becomes of a failure that is one of these.
    pub fn fate_of(&self, classes: &BTreeSet<String>) -> Fate {
        let fates: Vec<Fate> = classes.iter().map(|c| self.fate(c, false)).collect();
        fates.into_iter().find(|f| *f != Fate::End).unwrap_or(Fate::End)
    }

    /// Whether anything around here catches something.
    pub fn watched(&self) -> bool {
        !self.catches().1.is_empty()
    }

    /// The value of a `Result` that a helper gives, which fails with a text: here with a failure of
    /// the class.
    pub fn settle(&mut self, result: String, fate: Fate, class: &str) -> (String, u8) {
        self.helpers.insert("Error");
        let result = if fate == Fate::End { result } else { result + &self.as_error(class) };
        match fate {
            Fate::Value => self.unfold(result),
            Fate::Carried | Fate::Bare => {
                (format!("{result}.unwrap_or_else(|error| panic_any(error))"), ATOM)
            }
            Fate::End => {
                self.panics = true;
                (format!("{result}.unwrap()"), ATOM)
            }
        }
    }

    /// The value of an `Option`, or the failure that its lack is.
    pub fn or_failure(&mut self, option: String, fate: Fate, class: &str, message: Option<String>) -> String {
        match fate {
            Fate::Value => {
                let error = self.library_error(class, message);
                self.unfold(format!("{option}.ok_or_else(|| {error})")).0
            }
            Fate::Carried | Fate::Bare => {
                let error = self.library_error(class, message);
                format!("{option}.unwrap_or_else(|| panic_any({error}))")
            }
            Fate::End => {
                self.panics = true;
                format!("{option}.unwrap()")
            }
        }
    }

    /// The value that the program needs here, taken out of its `Option`. Only where something sees
    /// the failure does it say more than `unwrap`.
    pub fn needed(&mut self, v: Val, e: &Expr, write: bool) -> Val {
        if !self.p.needed.contains(&e.id) {
            return v;
        }
        let class = self.failure_class("Null");
        self.chosen.borrow_mut().insert((e.id, class.clone()));
        if !v.null || self.f.narrowed.contains(&e.id) {
            return v;
        }
        let fate = self.fate(&class, true);
        if matches!(fate, Fate::End | Fate::Bare) {
            return v;
        }
        let v = if v.code == "None" { Val { code: self.typed_none(v.ty), ..v } } else { v };
        let (option, mode) = self.lent_there(&v, write);
        let code = self.or_failure(option, fate, &class, Some("\"a missing value\"".into()));
        Val { code, prec: ATOM, mode, null: false, boxed: false, ty: v.ty }
    }

    /// Whether something sees that the object is missing where it can be.
    pub fn misses(&mut self, e: &Expr) -> bool {
        if !self.p.needed.contains(&e.id) || !self.f.null(self.f.of(e)) || self.f.narrowed.contains(&e.id) {
            return false;
        }
        let class = self.failure_class("Null");
        self.doing.push(e.id);
        let fate = self.fate(&class, true);
        self.doing.pop();
        !matches!(fate, Fate::End | Fate::Bare)
    }

    /// The one kind of index that is left to Rust where a guard sees it: what its panic says is
    /// the same for all of them.
    pub fn bare_index(&self) -> Option<String> {
        ["ArrayIndex", "Index", "TextIndex"]
            .iter()
            .filter_map(|k| self.p.failures.get(*k))
            .find(|c| self.failures.bare.contains(*c))
            .cloned()
    }

    /// The fate of an index into an array.
    pub fn element_fate(&mut self, index: &Expr) -> Fate {
        if self.f.within.contains(&index.id) { Fate::End } else { self.index_fate("ArrayIndex", true).0 }
    }

    /// The fate of an index into a list, an array or a text. `like_rust`: what Rust does with one
    /// that is out of bounds is a panic with the index and the length.
    pub fn index_fate(&mut self, kind: &str, like_rust: bool) -> (Fate, String) {
        let class = self.failure_class(kind);
        let fate = match self.fate(&class, true) {
            Fate::Bare if !like_rust || self.bare_index().as_ref() != Some(&class) => Fate::Carried,
            fate => fate,
        };
        if matches!(fate, Fate::Value | Fate::Carried) {
            self.kind_variant(&class);
        }
        self.panics |= fate == Fate::End;
        (fate, class)
    }

    // ---- the errors

    /// The kinds of failures that the value can be: those that get to its `catch`, or all.
    pub fn failures_in(&self, e: &Expr) -> Vec<String> {
        if let ExprKind::Local(n) = &e.kind
            && let Some(mine) = self.caught.get(n)
        {
            return mine.clone();
        }
        let mut all: BTreeSet<String> =
            self.p.created.iter().filter(|c| self.is_exception(c)).cloned().collect();
        all.extend(self.d.errors.keys().chain(&self.kinds).cloned());
        all.into_iter().collect()
    }

    pub fn kind_variant(&mut self, class: &str) -> String {
        self.kinds.insert(class.to_string());
        self.helpers.insert("Error");
        let short = self
            .p
            .classes
            .get(class)
            .map_or_else(|| class.rsplit('.').next().unwrap_or(class).to_string(), |c| c.short.clone());
        let bare = short
            .strip_suffix("Exception")
            .or(short.strip_suffix("Error"))
            .filter(|b| !b.is_empty())
            .unwrap_or(&short);
        self.function_name("kinds", class, &camel(bare), &camel(&short))
    }

    /// The fields that an exception of the program carries, its superclasses' too.
    pub fn error_fields(&self, class: &str) -> Vec<(String, String)> {
        let mut out = Vec::new();
        for s in self.p.supers(class) {
            out.extend(self.error_fields(s));
        }
        if let Some(c) = self.p.classes.get(class) {
            out.extend(c.fields.iter().map(|f| (class.to_string(), f.name.clone())));
        }
        out
    }

    /// The failures are told apart: a text says too little.
    pub fn tell(&mut self) {
        self.d.changed |= !std::mem::replace(&mut self.d.kinds, true);
    }

    /// The type of the failures: what is wrong, or only a text that says it.
    pub fn error_type(&self) -> &'static str {
        if self.d.kinds { "Error" } else { "String" }
    }

    pub fn kind_pattern(&mut self, class: &str) -> String {
        self.tell();
        let variant = self.kind_variant(class);
        match self.payload(class) {
            Payload::Nothing => format!("Error::{variant}"),
            Payload::Message => format!("Error::{variant}(..)"),
            Payload::Fields => format!("Error::{variant} {{ .. }}"),
        }
    }

    /// A name for the message of a failure of the class, whether that can be missing, and the
    /// pattern that gives it.
    pub fn message_pattern(&mut self, class: &str) -> Option<(String, bool, String)> {
        let (some, none) = self.made_with(class).message;
        if !some {
            return None;
        }
        self.tell();
        let variant = self.kind_variant(class);
        let name = self.free_name("message");
        let pattern = match self.payload(class) {
            Payload::Fields if self.message_field(class) == name => {
                format!("Error::{variant} {{ {name}, .. }}")
            }
            Payload::Fields => format!("Error::{variant} {{ {}: {name}, .. }}", self.message_field(class)),
            _ => format!("Error::{variant}({name})"),
        };
        Some((name, none, pattern))
    }

    /// What the failures of a class are made with: a message, where nothing makes one.
    fn made_with(&self, class: &str) -> Raised {
        let made = self.d.errors.get(class).copied().unwrap_or_default();
        if made.message == (false, false) { Raised { message: (true, false), ..made } } else { made }
    }

    fn payload(&self, class: &str) -> Payload {
        let made = self.made_with(class);
        if !self.error_fields(class).is_empty()
            || made.cause.0 && self.causes()
            || self.asks("exc.suppressed")
        {
            Payload::Fields
        } else if made.message.0 {
            Payload::Message
        } else {
            Payload::Nothing
        }
    }

    /// Whether a failure can be without a message.
    fn bare_messages(&self) -> bool {
        self.d.errors.values().any(|m| m.message.1)
    }

    pub fn library_error(&mut self, class: &str, message: Option<String>) -> String {
        self.error_of(class, Vec::new(), message, None)
    }

    /// `.map_err(..)`, which makes a failure of the class from the text that says what is wrong.
    pub fn as_error(&mut self, class: &str) -> String {
        let made = self.error_of(class, Vec::new(), Some("text".into()), None);
        if made == "text" {
            return String::new();
        }
        match made.strip_suffix("(text)") {
            Some(variant) => format!(".map_err({variant})"),
            None => format!(".map_err(|text| {made})"),
        }
    }

    /// The message that the arguments of a library's exception give, and its cause.
    fn message_and_cause(&mut self, args: &[Expr]) -> (Option<String>, Option<String>) {
        let mut message = None;
        let mut cause = None;
        for a in args {
            if self.p.needed.contains(&a.id)
                && (matches!(a.kind, ExprKind::Null) || crate::failures::absent(self.p, self.f, a))
            {
                self.error("an exception that is made without the cause that it needs");
            }
            let t = self.f.of(a);
            let exception = matches!(self.f.shape(t), Shape::Class(c) if self.is_exception(c));
            if matches!(a.kind, ExprKind::Null) {
                continue;
            }
            if exception {
                if self.causes() {
                    cause = Some(self.own_as(a, false, true).0);
                }
                if args.len() == 1 {
                    if self.d.kinds {
                        self.show_errors();
                    }
                    let v = self.val(a, false);
                    message = Some(format!("{}.to_string()", tight(&v.code, v.prec, ATOM)));
                }
            } else if self.f.null(t) {
                let own = self.own_as(a, true, true).0;
                message = Some(format!("?{own}"));
            } else if self.is_text(t) {
                let v = self.val(a, false);
                message = Some(match &a.kind {
                    ExprKind::Str(_) => v.code,
                    _ => self.to_own(v, Some(a), false, true).0,
                });
            } else {
                message = Some(self.shown(a));
            }
        }
        (message, cause)
    }

    /// Whether something asks an exception for its cause.
    pub fn causes(&self) -> bool {
        self.asks("exc.cause")
    }

    /// A constructor of the program's that only hands its one argument on as the message.
    fn plain_ctor(&self, class: &str, ctor: &str) -> bool {
        let Some(m) = self.p.methods.get(&(class.to_string(), ctor.to_string())) else { return false };
        match (m.body.as_deref(), &m.params[..]) {
            (Some([Stmt { kind: StmtKind::Construct { args, .. }, .. }]), [p]) => {
                matches!(&args[..], [Expr { kind: ExprKind::Local(n), .. }] if *n == p.name)
                    && p.ty == Type::Str
            }
            _ => false,
        }
    }

    pub fn new_exception(&mut self, class: &str, ctor: &str, args: &[Expr]) -> String {
        self.helpers.insert("Error");
        if ctor == "library" || self.plain_ctor(class, ctor) {
            let (message, cause) = self.message_and_cause(args);
            return self.error_of(class, Vec::new(), message, cause);
        }
        let key = (class.to_string(), ctor.to_string());
        self.want(Wanted::Method(key.clone()));
        let m = &self.p.methods[&key];
        let mut codes = Vec::new();
        for (i, (a, p)) in args.iter().zip(&m.params).enumerate() {
            let to = self.f.locals[&(key.clone(), p.name.clone())];
            let at = (key.clone(), i.to_string());
            codes.push(if self.d.owned_params.contains(&at) || self.is_copy(to) {
                self.own(a, to)
            } else {
                self.lend(a, to, false)
            });
        }
        let level = self.world_of(&key);
        if level > 0 {
            self.world(level);
            codes.push("world".into());
        }
        self.tell();
        format!("Error::{}({})", self.error_ctor_name(&key), codes.join(", "))
    }

    fn error_ctor_name(&mut self, key: &MethodKey) -> String {
        let base = snake(&self.kind_variant(&key.0));
        let several =
            self.p.methods.keys().filter(|(c, n)| *c == key.0 && n.starts_with("<init>")).count() > 1;
        let more = if several {
            let m = &self.p.methods[key];
            format!("with_{}", m.params.iter().map(|p| snake(&p.name)).collect::<Vec<_>>().join("_"))
        } else {
            "error".to_string()
        };
        self.function_name("Error", &format!("{}.{}", key.0, key.1), &base, &more)
    }

    /// A failure of the class. The message is a literal, a text of its own, or after a `?` one that
    /// can be missing.
    fn error_of(
        &mut self,
        class: &str,
        fields: Vec<String>,
        message: Option<String>,
        cause: Option<String>,
    ) -> String {
        let variant = self.kind_variant(class);
        let maybe = message.as_ref().is_some_and(|m| m.starts_with('?'));
        let had = |given: bool, maybe: bool| (given, !given || maybe);
        let (m, c) = (had(message.is_some(), maybe), had(cause.is_some(), false));
        let made = self.d.errors.entry(class.to_string()).or_default();
        let before = *made;
        made.message = (made.message.0 | m.0, made.message.1 | m.1);
        made.cause = (made.cause.0 | c.0, made.cause.1 | c.1);
        let made = *made;
        self.d.changed |= made != before;
        // What is not a text and no more has a kind.
        if made.message.1 || !fields.is_empty() || self.causes() || self.asks("exc.suppressed") {
            self.tell();
        }
        let own = |m: String| if m.starts_with('"') { format!("{m}.to_string()") } else { m };
        let message = match message {
            Some(m) if maybe => m[1..].to_string(),
            Some(m) if made.message.1 => format!("Some({})", own(m)),
            Some(m) => own(m),
            None => "None".to_string(),
        };
        if !self.d.kinds {
            return message;
        }
        match self.payload(class) {
            Payload::Nothing => format!("Error::{variant}"),
            Payload::Message => format!("Error::{variant}({message})"),
            Payload::Fields => {
                let mut list = fields;
                if made.message.0 {
                    let name = self.message_field(class);
                    list.push(if name == message { message } else { format!("{name}: {message}") });
                }
                if made.cause.0 && self.causes() {
                    list.push(match (cause, made.cause.1) {
                        (Some(c), true) => format!("cause: Some(Box::new({c}))"),
                        (Some(c), false) => format!("cause: Box::new({c})"),
                        (None, _) => "cause: None".to_string(),
                    });
                }
                if self.asks("exc.suppressed") {
                    list.push("suppressed: Vec::new()".into());
                }
                format!("Error::{variant} {{ {} }}", list.join(", "))
            }
        }
    }

    /// What the message is called among the fields of a class, which can have one of that name.
    fn message_field(&self, class: &str) -> &'static str {
        let taken = self.error_fields(class);
        let free = |name: &&str| !taken.iter().any(|(_, n)| n == name);
        ["message", "text", "wording"].into_iter().find(free).unwrap_or("said")
    }

    /// The constructor of one of the program's exceptions, as a function of `Error`.
    pub fn write_error_ctor(&mut self, key: &MethodKey) {
        let m = &self.p.methods[key];
        let params = self.parameters(key);
        let mut message = None;
        let mut cause = None;
        let mut fields: Vec<(String, String)> = Vec::new();
        let mut before = String::new();
        self.this = This::Fields;
        for s in m.body.as_deref().unwrap_or_default() {
            match &s.kind {
                StmtKind::Construct { args, .. } => {
                    (message, cause) = self.message_and_cause(args);
                    // Making the message changes something, which the rest can ask for.
                    let quiet = |e: &Expr| crate::infer::pure(e) || self.plan.touches.quiet(self.p, e, &[]);
                    if let Some(m) = message.clone()
                        && !args.iter().all(quiet)
                    {
                        let name = self.free_name("message");
                        before.push_str(&format!("let {name} = {};\n", m.trim_start_matches('?')));
                        message = Some(if m.starts_with('?') { format!("?{name}") } else { name });
                    }
                }
                StmtKind::Expr(Expr { kind: ExprKind::Assign { target, value }, .. }) if matches!(&target.kind, ExprKind::Field { obj, .. } if matches!(obj.kind, ExprKind::This)) =>
                {
                    let ExprKind::Field { class, name, .. } = &target.kind else { unreachable!("checked") };
                    let (t, null) = self.repr_of_field(class, name);
                    let boxed = self.field_boxed(class, name);
                    let code = self.own_there(value, t, null, boxed).0;
                    fields.retain(|(n, _)| n != name);
                    fields.push((name.clone(), code));
                }
                StmtKind::Fields => {}
                _ => before.push_str(&self.stmts(std::slice::from_ref(s), &body::Tail::None)),
            }
        }
        self.tell();
        let mut list = Vec::new();
        for (class, name) in self.error_fields(&key.0) {
            let rust = snake(&name);
            let code = match fields.iter().find(|(n, _)| *n == name) {
                Some((_, code)) => code.clone(),
                None => {
                    let (t, null) = self.repr_of_field(&class, &name);
                    self.empty_place(t, null)
                }
            };
            list.push(if rust == code { rust } else { format!("{rust}: {code}") });
        }
        // The message can use what the fields then take.
        if let Some(m) = message.clone()
            && list.iter().any(|f| {
                let code = super::given::unmarked(f.split_once(": ").map_or(f, |x| x.1));
                super::ops::is_name(code) && super::expr::mentions(&m, code)
            })
        {
            before.push_str(&format!("let message = {};\n", m.trim_start_matches('?')));
            message = Some(if m.starts_with('?') { "?message".into() } else { "message".into() });
        }
        let made = self.error_of(&key.0, list, message, cause);
        let name = self.error_ctor_name(key);
        let mut params: Vec<String> = params.iter().map(|p| p.shown(&format!("{before}{made}"))).collect();
        self.world_param(&mut params);
        let text = format!("fn {name}({}) -> Error {{\n{before}{made}\n}}\n", params.join(", "));
        self.put(items::Section::Error, key, text);
    }

    /// What went wrong where the class alone says it: `unsupported operation`.
    pub fn plainly(&self, class: &str) -> String {
        let short = self.p.classes.get(class).map_or(class.rsplit('.').next().unwrap_or(class), |c| &c.short);
        let short = ["Exception", "Error"].iter().find_map(|w| short.strip_suffix(w)).unwrap_or(short);
        if short.is_empty() { "failed".into() } else { snake(short).replace('_', " ") }
    }

    /// What a panic for the exception `e` says, as the arguments of `panic!`.
    pub fn panic_text(&mut self, e: &Expr) -> Option<String> {
        let ExprKind::New { ctor, args } = &e.kind else { return None };
        let Type::Class(class, _) = &e.ty else { return None };
        if ctor != "library" && !self.plain_ctor(class, ctor) || args.len() > 1 {
            return None;
        }
        let pieces = match args.first() {
            Some(a) => {
                let t = self.f.of(a);
                if !a.ty.is_prim() && !self.is_text(t) || self.f.null(t) {
                    return None;
                }
                self.pieces_of(&[a])
            }
            None => vec![Piece::Text(self.plainly(class))],
        };
        let code = self.code_of("panic!", "", &pieces);
        Some(code.strip_prefix("panic!(")?.strip_suffix(')')?.to_string())
    }

    pub fn exception_op(&mut self, name: &str, args: &[Expr], ty: Ty) -> Val {
        if name == "exc.message"
            && let ExprKind::Local(of) = &args[0].kind
            && let Some((code, null)) = self.messages.get(of).cloned()
        {
            let mode = if self.asked_once.contains(of) { Mode::Own } else { Mode::Place };
            return Val { code, prec: ATOM, mode, ty, null, boxed: false };
        }
        let v = self.val(&args[0], name == "exc.add_suppressed");
        let v = self.solid(v, name == "exc.add_suppressed");
        let base = tight(&v.code, v.prec, ATOM);
        self.helpers.insert("Error");
        match name {
            "exc.add_suppressed"
                if super::expr::same_place(&args[0], &args[1]) || matches!(args[1].kind, ExprKind::Null) =>
            {
                let code = self.error("an exception that suppresses itself, or null");
                self.own_val(code, ATOM, ty)
            }
            // Nothing asks for them.
            "exc.add_suppressed" if !self.asks("exc.suppressed") => self.own_val("()", ATOM, ty),
            "exc.add_suppressed" => {
                let more = self.own_as(&args[1], false, true).0;
                self.own_val(format!("{base}.suppressed_mut().push({more})"), ATOM, ty)
            }
            "exc.message" if !self.d.kinds => {
                let once = matches!(&args[0].kind, ExprKind::Local(of) if self.asked_once.contains(of));
                Val { ty, mode: if once { Mode::Own } else { v.mode }, ..v }
            }
            "exc.message" => Val {
                mode: Mode::Ref,
                null: self.bare_messages(),
                ..self.own_val(format!("{base}.message()"), ATOM, ty)
            },
            "exc.text" => {
                self.show_errors();
                self.own_val(format!("{base}.to_string()"), ATOM, ty)
            }
            "exc.cause" => {
                Val { null: true, mode: Mode::Ref, ..self.own_val(format!("{base}.cause()"), ATOM, ty) }
            }
            "exc.suppressed" => {
                Val { mode: Mode::Ref, ..self.own_val(format!("{base}.suppressed()"), ATOM, ty) }
            }
            "exc.print" => {
                self.show_errors();
                self.own_val(format!("eprintln!(\"{{}}\", {base})"), ATOM, ty)
            }
            _ => {
                let code = self.error(format!("the operation {name}"));
                self.own_val(code, ATOM, ty)
            }
        }
    }

    /// The text of a failure is shown, which begins with its class.
    pub fn show_errors(&mut self) {
        self.tell();
        self.errors_shown = true;
    }

    /// The name of the class of the object `e`.
    pub fn class_name(&mut self, e: &Expr, full: bool, ty: Ty) -> Val {
        let v = self.val(e, false);
        let v = self.solid(v, false);
        let Shape::Class(c) = self.f.shape(v.ty).clone() else {
            let library = match self.f.shape(v.ty) {
                Shape::Str => Some("String"),
                Shape::Prim(Type::Bool) => Some("Boolean"),
                Shape::Prim(Type::Char) => Some("Character"),
                Shape::Prim(Type::I8 | Type::U8) => Some("Byte"),
                Shape::Prim(Type::I16) => Some("Short"),
                Shape::Prim(Type::I32) => Some("Integer"),
                Shape::Prim(Type::I64) => Some("Long"),
                Shape::Prim(Type::F32) => Some("Float"),
                Shape::Prim(Type::F64) => Some("Double"),
                _ => None,
            };
            if let Some(name) = library.filter(|_| crate::simplify::pure(e)) {
                let name = if full { format!("java.lang.{name}") } else { name.to_string() };
                return self.own_val(super::text::literal(&name), ATOM, ty);
            }
            let code = self.error("the class of a value that is no object of the program's");
            return self.own_val(code, ATOM, ty);
        };
        let family = self.family(&c).clone();
        // An exception that is caught as one of a library class can be another of those.
        let one = match self.is_exception(&c) {
            true => family.members == [c.clone()],
            false => family.members.len() == 1,
        };
        if one || family.form == Form::Constants {
            let class = &self.p.classes[family.members.first().unwrap_or(&c)];
            let name = if full {
                crate::simplify::binary(&class.name)
            } else {
                crate::simplify::simple(&class.name).to_string()
            };
            return self.own_val(super::text::literal(&name), ATOM, ty);
        }
        let i = self.family_index(&c);
        self.want(Wanted::ClassName(i, full));
        let base = tight(&v.code, v.prec, ATOM);
        let base = if self.pooled(&c) {
            let pool = {
                let name = self.type_name(&c);
                self.pool(&name)
            };
            self.world(1);
            Self::slot(&pool, &v.code, v.prec)
        } else {
            base
        };
        self.own_val(format!("{base}.{}()", if full { "class_name" } else { "short_name" }), ATOM, ty)
    }

    /// `Error`, with what the program uses of it.
    pub fn error_types(&mut self, rest: &str) -> String {
        if !self.d.kinds {
            return String::new();
        }
        let (causes, suppressed) = (self.causes(), self.asks("exc.suppressed"));
        let mut classes: Vec<String> = self.kinds.iter().cloned().collect();
        classes.sort_by_key(|k| self.p.classes.get(k).map_or(0, |c| c.order()));
        let own = self.section(items::Section::Error);
        // A failure that nothing catches ends the program where it happens, without a kind.
        let there = [rest, &own].into_iter().flat_map(|t| {
            let after = |(i, of): (usize, &str)| {
                t[i + of.len()..].split(|c: char| !c.is_alphanumeric() && c != '_').next().unwrap_or("")
            };
            t.match_indices("Error::").map(after)
        });
        let there: HashSet<&str> = there.collect();
        let mut named = |k: &String| there.contains(self.kind_variant(k).as_str());
        let some: Vec<String> = classes.iter().filter(|k| named(k)).cloned().collect();
        // Whether each has a message decides what `message` gives, which the code before knows.
        let told = |of: &[String]| of.iter().all(|k| self.made_with(k).message == (true, false));
        if !some.is_empty() && told(&some) == told(&classes) {
            classes = some;
        }
        let compared = if self.kinds_compared { ", PartialEq" } else { "" };
        let mut out = format!("/// What can go wrong.\n#[derive(Clone, Debug{compared})]\nenum Error {{\n");
        // The kinds, each with the pattern for its message, and with what that gives.
        let mut kinds: Vec<(String, String, Raised)> = Vec::new();
        for k in &classes {
            let variant = self.kind_variant(k);
            let made = self.made_with(k);
            let text = if made.message.1 { "Option<String>" } else { "String" };
            let mut pattern = format!("Error::{variant}");
            out.push_str(&variant);
            match self.payload(k) {
                Payload::Nothing => {}
                Payload::Message => {
                    out.push_str(&format!("({text})"));
                    pattern.push_str("(message)");
                }
                Payload::Fields => {
                    let mut list = Vec::new();
                    for (class, name) in self.error_fields(k) {
                        let (t, null) = self.repr_of_field(&class, &name);
                        let mut ty = self.ty_with(t, false);
                        if self.field_boxed(&class, &name) {
                            ty = format!("Box<{ty}>");
                        }
                        let ty = if null { format!("Option<{ty}>") } else { ty };
                        list.push(format!("{}: {ty}", snake(&name)));
                    }
                    pattern.push_str(" { .. }");
                    if made.message.0 {
                        let name = self.message_field(k);
                        list.push(format!("{name}: {text}"));
                        let bound =
                            if name == "message" { "message".into() } else { format!("{name}: message") };
                        pattern = format!("Error::{variant} {{ {bound}, .. }}");
                    }
                    if causes && made.cause.0 {
                        list.push(
                            if made.cause.1 { "cause: Option<Box<Error>>" } else { "cause: Box<Error>" }
                                .into(),
                        );
                    }
                    if suppressed {
                        list.push("suppressed: Vec<Error>".into());
                    }
                    out.push_str(&format!(" {{ {} }}", list.join(", ")));
                }
            }
            out.push_str(",\n");
            kinds.push((k.clone(), pattern, made));
        }
        out.push_str("}\n\n");
        let helped = crate::support::text(&self.helpers, rest).unwrap_or_default();
        let asked = |what: &str| [rest, &own, &helped].iter().any(|t| t.contains(what));
        let any = |of: &dyn Fn(&Raised) -> bool| -> Vec<&str> {
            kinds.iter().filter(|k| of(&k.2)).map(|k| k.1.as_str()).collect()
        };
        let mut methods = String::new();
        let told = asked(".message()");
        if told {
            let (all, some, none) =
                (any(&|m| !m.message.1), any(&|m| m.message.0 && m.message.1), any(&|m| !m.message.0));
            let bare = !(some.is_empty() && none.is_empty());
            let mut arms = String::new();
            for (patterns, gives) in [
                (all, if bare { "Some(message)" } else { "message" }),
                (some, "message.as_deref()"),
                (none, "None"),
            ] {
                if !patterns.is_empty() {
                    arms.push_str(&format!("{} => {gives},\n", patterns.join(" | ")));
                }
            }
            let ty = if bare { "Option<&str>" } else { "&str" };
            methods.push_str(&format!("fn message(&self) -> {ty} {{\nmatch self {{\n{arms}}}\n}}\n\n"));
        }
        if causes {
            let mut arms = String::new();
            for (maybe, gives) in [(false, "Some(cause)"), (true, "cause.as_deref()")] {
                let with = kinds.iter().filter(|k| k.2.cause == (true, maybe));
                let with: Vec<String> =
                    with.map(|k| format!("Error::{} {{ cause, .. }}", self.kind_variant(&k.0))).collect();
                if !with.is_empty() {
                    arms.push_str(&format!("{} => {gives},\n", with.join(" | ")));
                }
            }
            if kinds.iter().any(|k| !k.2.cause.0) {
                arms.push_str("_ => None,\n");
            }
            methods
                .push_str(&format!("fn cause(&self) -> Option<&Error> {{\nmatch self {{\n{arms}}}\n}}\n\n"));
        }
        let names: Vec<String> = classes.iter().map(|k| self.kind_variant(k)).collect();
        let every: Vec<String> = names.iter().map(|v| format!("Error::{v} {{ suppressed, .. }}")).collect();
        let every = every.join(" | ");
        if asked(".suppressed()") {
            methods.push_str(&format!("/// The failures of closing what this one left.\nfn suppressed(&self) -> &[Error] {{\nmatch self {{\n{every} => suppressed,\n}}\n}}\n\n"));
        }
        if asked(".suppressed_mut()") {
            methods.push_str(&format!("fn suppressed_mut(&mut self) -> &mut Vec<Error> {{\nmatch self {{\n{every} => suppressed,\n}}\n}}\n\n"));
        }
        let full = |k: &str| crate::simplify::binary(k);
        for (word, long) in [("short_name", false), ("class_name", true)] {
            if self.error_names.contains(&long) {
                let mut arms = String::new();
                for k in &classes {
                    let short = self.p.classes.get(k).map_or(k.clone(), |c| c.short.clone());
                    let name = super::text::literal(&if long { full(k) } else { short });
                    arms.push_str(&format!("{} => {name},\n", self.kind_pattern(k)));
                }
                methods.push_str(&format!(
                    "fn {word}(&self) -> &'static str {{\nmatch self {{\n{arms}}}\n}}\n\n"
                ));
            }
        }
        methods.push_str(&own);
        if !methods.is_empty() {
            out.push_str(&format!("impl Error {{\n{methods}}}\n\n"));
        }
        let says = kinds.iter().any(|k| k.2.message.0);
        if self.errors_shown || says && !told {
            let mut arms = String::new();
            if self.errors_shown {
                for (k, pattern, made) in &kinds {
                    let name = full(k).replace('{', "{{").replace('}', "}}");
                    if made.message.0 {
                        let with = if made.message.1 { some_message(pattern) } else { pattern.clone() };
                        arms.push_str(&format!("{with} => write!(f, \"{name}: {{message}}\"),\n"));
                    }
                    if made.message.1 {
                        let without = self.kind_pattern(k);
                        arms.push_str(&format!(
                            "{without} => f.write_str({}),\n",
                            super::text::literal(&full(k))
                        ));
                    }
                }
            } else {
                let texts: Vec<String> = kinds
                    .iter()
                    .filter(|k| k.2.message.0)
                    .map(|k| if k.2.message.1 { some_message(&k.1) } else { k.1.clone() })
                    .collect();
                arms.push_str(&format!("{} => f.write_str(message),\n", texts.join(" | ")));
                if self.bare_messages() {
                    arms.push_str("_ => write!(f, \"{self:?}\"),\n");
                }
            }
            out.push_str(&format!("impl fmt::Display for Error {{\nfn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {{\nmatch self {{\n{arms}}}\n}}\n}}\n\n"));
        }
        out
    }
}

/// How the variant of a class of failures holds what they are made with.
enum Payload {
    Nothing,
    /// Only a message.
    Message,
    /// Fields with names.
    Fields,
}

/// The pattern of a message that can be missing, where it is there.
fn some_message(pattern: &str) -> String {
    match pattern.strip_suffix("(message)") {
        Some(variant) => format!("{variant}(Some(message))"),
        None if pattern.contains(": message") => pattern.replace(": message", ": Some(message)"),
        None => pattern.replace("{ message", "{ message: Some(message)"),
    }
}
