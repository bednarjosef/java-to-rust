//! Core: a program as its meaning, with nothing of the language it came from left implicit.
//! Front ends write it as JSON (docs/central-layer.md); everything after them reads only this.

use serde::Deserialize;

#[derive(Deserialize, Clone, Debug)]
pub struct Program {
    pub language: String,
    /// What `+` does past the end of its type's range, unless an operation says otherwise.
    pub overflow: Overflow,
    pub manner: Manner,
    /// The class and the method that the program starts with.
    pub entry: (String, String),
    /// Core's names of the failures its operations raise, and the program's exception for each. An
    /// operation can have one of its own, under the operation's name.
    #[serde(default)]
    pub failures: std::collections::BTreeMap<String, String>,
    /// What those failures say, under the same names; `{}` stands for the value they are about.
    #[serde(default)]
    pub messages: std::collections::BTreeMap<String, String>,
    /// What the program can call the classes of plain values: `I32` is a `java.lang.Integer`.
    #[serde(default)]
    pub names: std::collections::BTreeMap<String, String>,
    pub classes: Vec<Class>,
}

/// The methods that texts, comparisons and collections ask of an object.
pub const ASKED: [&str; 5] = ["toString/0", "equals/1", "hashCode/0", "compareTo/1", "literal/0"];

#[derive(Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Overflow {
    /// Two's complement, as Java's and C's unsigned.
    Wrap,
    /// The program stops: a language whose numbers have no range, run in 64 bits.
    Trap,
}

/// What languages do in ways of their own where Core's operations leave it open.
#[derive(Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Manner {
    pub texts: Texts,
    pub positions: Positions,
    pub hashed: Hashed,
    #[serde(default)]
    pub fractions: Fractions,
}

/// How numbers with a fraction compare where they are sorted, or parts of what is compared.
#[derive(Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Fractions {
    /// By their bits: `-0.0` is below `0.0`, and what is not a number is above all others.
    #[default]
    Total,
    /// As `<` and `==` compare them.
    Compared,
}

/// How a value is written as text.
#[derive(Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Texts {
    /// `true`, `null`, `1.0E10`, `[a, b]`, `{k=v}`: a text in a container is written as it is.
    #[default]
    Bare,
    /// `True`, `None`, `1e+16`, `['a', 'b']`, `{'k': 1}`, `(1, 2)`: a container is written as the
    /// program would write it.
    Literal,
}

/// What the positions and the length of a text count.
#[derive(Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Positions {
    /// 16-bit units.
    #[default]
    Units,
    /// Characters.
    Characters,
}

/// In which order a hashed map or set gives its elements.
#[derive(Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Hashed {
    /// By the hash codes that the language defines.
    Buckets,
    /// The language leaves it open: a program cannot count on any.
    #[default]
    Open,
}

#[derive(Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClassKind {
    Class,
    Interface,
    Enum,
    Record,
    Exception,
}

#[derive(Deserialize, Clone, Debug)]
pub struct Class {
    pub name: String,
    pub short: String,
    pub kind: ClassKind,
    pub params: Vec<String>,
    #[serde(rename = "abstract")]
    pub is_abstract: bool,
    pub supers: Vec<Type>,
    pub fields: Vec<Field>,
    pub methods: Vec<Method>,
    #[serde(default)]
    pub constants: Vec<Constant>,
    #[serde(default)]
    pub file: String,
    /// The whole name of the class in the program's own language, where it is not `name`.
    #[serde(default)]
    pub source: Option<String>,
    /// Where the class is in the program.
    #[serde(skip)]
    pub place: u32,
}

impl Class {
    pub fn order(&self) -> u32 {
        self.place
    }
}

/// The statics of a class get their first values in the order they are in. One of type `Void` is
/// code: its value is computed for what that does.
#[derive(Deserialize, Clone, Debug)]
pub struct Field {
    pub name: String,
    pub ty: Type,
    #[serde(rename = "static")]
    pub is_static: bool,
    #[serde(rename = "final")]
    pub is_final: bool,
    pub init: Option<Expr>,
    /// How many statements of the class's own `<fields>` code run before the field's first value.
    #[serde(default)]
    pub at: usize,
}

/// A constant of an enum: `class` is the class of its own body, if it has one.
#[derive(Deserialize, Clone, Debug)]
pub struct Constant {
    pub name: String,
    pub class: Option<String>,
    pub ctor: String,
    pub args: Vec<Expr>,
}

#[derive(Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum MethodKind {
    Instance,
    Static,
    Ctor,
}

#[derive(Deserialize, Clone, Debug)]
pub struct Method {
    pub name: String,
    pub short: String,
    pub kind: MethodKind,
    pub params: Vec<Param>,
    pub ret: Type,
    pub body: Option<Vec<Stmt>>,
    pub tparams: Vec<String>,
    #[serde(default)]
    pub line: u32,
}

#[derive(Deserialize, Clone, Debug)]
pub struct Param {
    pub name: String,
    pub ty: Type,
}

#[derive(Deserialize, Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Type {
    Void,
    Bool,
    I8,
    I16,
    I32,
    I64,
    Char,
    F32,
    F64,
    Str,
    Null,
    /// Any value: what flows into it says what it is.
    Any,
    Builder,
    Random,
    Input,
    Class(String, Vec<Type>),
    Var(String),
    /// A number, a truth value or a character that may also be missing.
    Boxed(Box<Type>),
    Array(Box<Type>),
    List(Box<Type>),
    Deque(Box<Type>),
    Set(Box<Type>),
    Map(Box<Type>, Box<Type>),
    Entry(Box<Type>, Box<Type>),
    /// Any number of values side by side, each of a type of its own.
    Tuple(Vec<Type>),
    Opt(Box<Type>),
    Iter(Box<Type>),
    Stream(Box<Type>),
    Collector(Box<Type>, Box<Type>),
    Fn(Vec<Type>, Box<Type>),
}

impl Type {
    pub fn is_number(&self) -> bool {
        matches!(self, Type::I8 | Type::I16 | Type::I32 | Type::I64 | Type::F32 | Type::F64)
    }

    pub fn is_int(&self) -> bool {
        matches!(self, Type::I8 | Type::I16 | Type::I32 | Type::I64)
    }

    pub fn is_float(&self) -> bool {
        matches!(self, Type::F32 | Type::F64)
    }

    pub fn is_prim(&self) -> bool {
        self.is_number() || matches!(self, Type::Bool | Type::Char)
    }

    /// The types directly in this one.
    pub fn parts(&self) -> Vec<Type> {
        let mut out = Vec::new();
        self.map(&mut |t| {
            out.push(t.clone());
            Type::Void
        });
        out
    }

    /// Whether the type leaves open what the value is.
    pub fn vague(&self) -> bool {
        *self == Type::Any || self.parts().iter().any(Type::vague)
    }

    /// The type with a type from `new` for each `Any` in it.
    pub fn open(&self, new: &mut impl FnMut() -> Type) -> Type {
        fn go(t: &Type, new: &mut dyn FnMut() -> Type) -> Type {
            match t {
                Type::Any => new(),
                t => t.map(&mut |t| go(t, new)),
            }
        }
        go(self, new)
    }

    /// The type with `f` applied to each type in it.
    pub fn map(&self, f: &mut impl FnMut(&Type) -> Type) -> Type {
        let mut b = |t: &Type| Box::new(f(t));
        match self {
            Type::Boxed(t) => Type::Boxed(b(t)),
            Type::Array(t) => Type::Array(b(t)),
            Type::List(t) => Type::List(b(t)),
            Type::Deque(t) => Type::Deque(b(t)),
            Type::Set(t) => Type::Set(b(t)),
            Type::Opt(t) => Type::Opt(b(t)),
            Type::Iter(t) => Type::Iter(b(t)),
            Type::Stream(t) => Type::Stream(b(t)),
            Type::Map(k, v) => Type::Map(b(k), b(v)),
            Type::Entry(k, v) => Type::Entry(b(k), b(v)),
            Type::Collector(k, v) => Type::Collector(b(k), b(v)),
            Type::Fn(p, r) => {
                let r = b(r);
                Type::Fn(p.iter().map(f).collect(), r)
            }
            Type::Class(n, args) => Type::Class(n.clone(), args.iter().map(f).collect()),
            Type::Tuple(parts) => Type::Tuple(parts.iter().map(f).collect()),
            other => other.clone(),
        }
    }
}

pub type ExprId = u32;

#[derive(Deserialize, Clone, Debug)]
pub struct Expr {
    /// Given once the program is specialized, so that every copy of a generic method has its own.
    #[serde(skip)]
    pub id: ExprId,
    #[serde(rename = "t")]
    pub ty: Type,
    #[serde(rename = "l")]
    pub line: u32,
    #[serde(rename = "k")]
    pub kind: ExprKind,
}

#[derive(Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    And,
    Or,
    Xor,
    Shl,
    Shr,
    UShr,
    Lt,
    Le,
    Gt,
    Ge,
    Eq,
    Ne,
}

#[derive(Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnOp {
    Neg,
    Not,
    BitNot,
}

#[derive(Deserialize, Clone, Debug)]
pub enum ExprKind {
    Null,
    Bool(bool),
    Int(i64),
    /// The number's text, since JSON has neither infinities nor all of its digits.
    Float(String),
    Char(u32),
    Str(String),
    Local(String),
    This,
    Field {
        obj: Box<Expr>,
        class: String,
        name: String,
    },
    Static {
        class: String,
        name: String,
    },
    Enum {
        class: String,
        name: String,
    },
    Index {
        array: Box<Expr>,
        index: Box<Expr>,
    },
    Assign {
        target: Box<Expr>,
        value: Box<Expr>,
    },
    /// `target op= value`, computed in the type `at`; `post` gives the value before.
    Update {
        target: Box<Expr>,
        op: BinOp,
        value: Box<Expr>,
        at: Type,
        post: bool,
    },
    Unary {
        op: UnOp,
        e: Box<Expr>,
    },
    Binary {
        op: BinOp,
        l: Box<Expr>,
        r: Box<Expr>,
    },
    Logic {
        and: bool,
        l: Box<Expr>,
        r: Box<Expr>,
    },
    Cond {
        c: Box<Expr>,
        t: Box<Expr>,
        e: Box<Expr>,
    },
    /// To the expression's own type: between numbers, or to a class.
    Cast(Box<Expr>),
    /// Whether an object is one of a class (never when it is null).
    Is {
        e: Box<Expr>,
        class: Type,
    },
    Call {
        class: String,
        on: Option<Type>,
        method: String,
        recv: Option<Box<Expr>>,
        args: Vec<Expr>,
        /// Exactly this class's method, whatever class the object is of.
        direct: bool,
        targs: Vec<Type>,
    },
    New {
        ctor: String,
        args: Vec<Expr>,
    },
    /// `method`: the function is an object of one of the program's interfaces, whose method it is.
    Lambda {
        params: Vec<Param>,
        body: Vec<Stmt>,
        #[serde(default)]
        method: Option<String>,
    },
    /// One of the operations every language's library has: `list.push`, `map.get`, ...
    Op(String, Vec<Expr>),
    Concat(Vec<Expr>),
    Match {
        subject: Box<Expr>,
        arms: Vec<Arm>,
    },
    NewArray(Vec<Expr>),
    Items(Vec<Expr>),
}

#[derive(Deserialize, Clone, Debug)]
pub struct Arm {
    pub pats: Vec<Pat>,
    pub guard: Option<Expr>,
    pub body: Vec<Stmt>,
}

#[derive(Deserialize, Clone, Debug)]
pub enum Pat {
    Default,
    Null,
    Const(Expr),
    Type { class: Type, bind: Option<String> },
    Record { class: Type, fields: Vec<String>, subs: Vec<Pat> },
}

#[derive(Deserialize, Clone, Debug)]
pub struct Stmt {
    #[serde(rename = "l")]
    pub line: u32,
    #[serde(rename = "k")]
    pub kind: StmtKind,
}

#[derive(Deserialize, Clone, Debug)]
pub enum StmtKind {
    Let {
        name: String,
        ty: Type,
        init: Option<Expr>,
    },
    Expr(Expr),
    If {
        c: Expr,
        t: Vec<Stmt>,
        e: Vec<Stmt>,
    },
    Loop {
        label: Option<String>,
        cond: Option<Expr>,
        update: Vec<Stmt>,
        body: Vec<Stmt>,
        after: bool,
    },
    Each {
        label: Option<String>,
        name: String,
        ty: Type,
        over: Expr,
        body: Vec<Stmt>,
    },
    Return(Option<Expr>),
    Break(Option<String>),
    Continue(Option<String>),
    Throw(Expr),
    Block(Vec<Stmt>),
    Labeled {
        label: String,
        body: Vec<Stmt>,
    },
    Yield(Expr),
    Try {
        resources: Vec<Resource>,
        body: Vec<Stmt>,
        catches: Vec<Catch>,
        #[serde(rename = "finally")]
        last: Vec<Stmt>,
    },
    /// In a constructor: another constructor of the class, or its superclass's, on this object.
    Construct {
        on: Type,
        ctor: String,
        args: Vec<Expr>,
    },
    /// In a constructor: where the class's fields get their first values.
    Fields,
}

#[derive(Deserialize, Clone, Debug)]
pub struct Resource {
    pub name: String,
    pub ty: Type,
    pub init: Expr,
    pub close: Expr,
}

#[derive(Deserialize, Clone, Debug)]
pub struct Catch {
    pub classes: Vec<String>,
    pub name: String,
    pub ty: Type,
    pub body: Vec<Stmt>,
}

/// Calls `f` on each expression directly in `e`, and `s` on each statement directly in it.
pub fn children<'a>(e: &'a Expr, f: &mut dyn FnMut(&'a Expr), s: &mut dyn FnMut(&'a Stmt)) {
    match &e.kind {
        ExprKind::Field { obj, .. } => f(obj),
        ExprKind::Index { array, index } => {
            f(array);
            f(index);
        }
        ExprKind::Assign { target, value } | ExprKind::Update { target, value, .. } => {
            f(target);
            f(value);
        }
        ExprKind::Unary { e, .. } | ExprKind::Cast(e) | ExprKind::Is { e, .. } => f(e),
        ExprKind::Binary { l, r, .. } | ExprKind::Logic { l, r, .. } => {
            f(l);
            f(r);
        }
        ExprKind::Cond { c, t, e } => {
            f(c);
            f(t);
            f(e);
        }
        ExprKind::Call { recv, args, .. } => {
            if let Some(r) = recv {
                f(r);
            }
            args.iter().for_each(f);
        }
        ExprKind::New { args, .. }
        | ExprKind::Op(_, args)
        | ExprKind::Concat(args)
        | ExprKind::NewArray(args)
        | ExprKind::Items(args) => args.iter().for_each(f),
        ExprKind::Lambda { body, .. } => body.iter().for_each(s),
        ExprKind::Match { subject, arms } => {
            f(subject);
            for arm in arms {
                arm.guard.iter().for_each(&mut *f);
                arm.body.iter().for_each(&mut *s);
            }
        }
        _ => {}
    }
}

/// Calls `f` on each expression directly in `s`, and `g` on each statement directly in it.
pub fn stmt_children<'a>(s: &'a Stmt, f: &mut dyn FnMut(&'a Expr), g: &mut dyn FnMut(&'a Stmt)) {
    match &s.kind {
        StmtKind::Let { init, .. } => init.iter().for_each(f),
        StmtKind::Expr(e) | StmtKind::Throw(e) | StmtKind::Yield(e) => f(e),
        StmtKind::Return(e) => e.iter().for_each(f),
        StmtKind::If { c, t, e } => {
            f(c);
            t.iter().chain(e).for_each(g);
        }
        StmtKind::Loop { cond, update, body, .. } => {
            cond.iter().for_each(f);
            body.iter().chain(update).for_each(g);
        }
        StmtKind::Each { over, body, .. } => {
            f(over);
            body.iter().for_each(g);
        }
        StmtKind::Block(body) | StmtKind::Labeled { body, .. } => body.iter().for_each(g),
        StmtKind::Try { resources, body, catches, last } => {
            for r in resources {
                f(&r.init);
                f(&r.close);
            }
            body.iter().for_each(&mut *g);
            for c in catches {
                c.body.iter().for_each(&mut *g);
            }
            last.iter().for_each(g);
        }
        StmtKind::Construct { args, .. } => args.iter().for_each(f),
        StmtKind::Break(_) | StmtKind::Continue(_) | StmtKind::Fields => {}
    }
}

/// Walks every expression and statement under `body`, outermost first.
pub fn walk<'a>(body: &'a [Stmt], f: &mut dyn FnMut(&'a Expr), g: &mut dyn FnMut(&'a Stmt)) {
    for s in body {
        walk_stmt(s, f, g);
    }
}

pub fn walk_stmt<'a>(s: &'a Stmt, f: &mut dyn FnMut(&'a Expr), g: &mut dyn FnMut(&'a Stmt)) {
    g(s);
    let mut exprs = Vec::new();
    let mut stmts = Vec::new();
    stmt_children(s, &mut |e| exprs.push(e), &mut |s| stmts.push(s));
    for e in exprs {
        walk_expr(e, f, g);
    }
    for s in stmts {
        walk_stmt(s, f, g);
    }
}

pub fn walk_expr<'a>(e: &'a Expr, f: &mut dyn FnMut(&'a Expr), g: &mut dyn FnMut(&'a Stmt)) {
    f(e);
    let mut exprs = Vec::new();
    let mut stmts = Vec::new();
    children(e, &mut |e| exprs.push(e), &mut |s| stmts.push(s));
    for e in exprs {
        walk_expr(e, f, g);
    }
    for s in stmts {
        walk_stmt(s, f, g);
    }
}

/// Rewrites a tree bottom up: `f` gets every expression after its parts have been rewritten.
pub fn rewrite_stmts(body: &mut Vec<Stmt>, f: &mut dyn FnMut(&mut Expr)) {
    for s in body {
        rewrite_stmt(s, f);
    }
}

pub fn rewrite_stmt(s: &mut Stmt, f: &mut dyn FnMut(&mut Expr)) {
    match &mut s.kind {
        StmtKind::Let { init, .. } => init.iter_mut().for_each(|e| rewrite(e, f)),
        StmtKind::Expr(e) | StmtKind::Throw(e) | StmtKind::Yield(e) => rewrite(e, f),
        StmtKind::Return(e) => e.iter_mut().for_each(|e| rewrite(e, f)),
        StmtKind::If { c, t, e } => {
            rewrite(c, f);
            rewrite_stmts(t, f);
            rewrite_stmts(e, f);
        }
        StmtKind::Loop { cond, update, body, .. } => {
            cond.iter_mut().for_each(|e| rewrite(e, f));
            rewrite_stmts(body, f);
            rewrite_stmts(update, f);
        }
        StmtKind::Each { over, body, .. } => {
            rewrite(over, f);
            rewrite_stmts(body, f);
        }
        StmtKind::Block(body) | StmtKind::Labeled { body, .. } => rewrite_stmts(body, f),
        StmtKind::Try { resources, body, catches, last } => {
            for r in resources {
                rewrite(&mut r.init, f);
                rewrite(&mut r.close, f);
            }
            rewrite_stmts(body, f);
            for c in catches {
                rewrite_stmts(&mut c.body, f);
            }
            rewrite_stmts(last, f);
        }
        StmtKind::Construct { args, .. } => args.iter_mut().for_each(|e| rewrite(e, f)),
        StmtKind::Break(_) | StmtKind::Continue(_) | StmtKind::Fields => {}
    }
}

pub fn rewrite(e: &mut Expr, f: &mut dyn FnMut(&mut Expr)) {
    match &mut e.kind {
        ExprKind::Field { obj, .. } => rewrite(obj, f),
        ExprKind::Index { array, index } => {
            rewrite(array, f);
            rewrite(index, f);
        }
        ExprKind::Assign { target, value } | ExprKind::Update { target, value, .. } => {
            rewrite(target, f);
            rewrite(value, f);
        }
        ExprKind::Unary { e, .. } | ExprKind::Cast(e) | ExprKind::Is { e, .. } => rewrite(e, f),
        ExprKind::Binary { l, r, .. } | ExprKind::Logic { l, r, .. } => {
            rewrite(l, f);
            rewrite(r, f);
        }
        ExprKind::Cond { c, t, e } => {
            rewrite(c, f);
            rewrite(t, f);
            rewrite(e, f);
        }
        ExprKind::Call { recv, args, .. } => {
            recv.iter_mut().for_each(|e| rewrite(e, f));
            args.iter_mut().for_each(|e| rewrite(e, f));
        }
        ExprKind::New { args, .. }
        | ExprKind::Op(_, args)
        | ExprKind::Concat(args)
        | ExprKind::NewArray(args)
        | ExprKind::Items(args) => args.iter_mut().for_each(|e| rewrite(e, f)),
        ExprKind::Lambda { body, .. } => rewrite_stmts(body, f),
        ExprKind::Match { subject, arms } => {
            rewrite(subject, f);
            for arm in arms {
                for p in &mut arm.pats {
                    if let Pat::Const(e) = p {
                        rewrite(e, f);
                    }
                }
                arm.guard.iter_mut().for_each(|e| rewrite(e, f));
                rewrite_stmts(&mut arm.body, f);
            }
        }
        _ => {}
    }
    f(e);
}

/// Calls `f` on each expression directly in `e`, and `s` on each list of statements in it.
pub fn children_mut(e: &mut Expr, f: &mut dyn FnMut(&mut Expr), s: &mut dyn FnMut(&mut Vec<Stmt>)) {
    match &mut e.kind {
        ExprKind::Field { obj, .. } => f(obj),
        ExprKind::Index { array: a, index: b }
        | ExprKind::Assign { target: a, value: b }
        | ExprKind::Update { target: a, value: b, .. }
        | ExprKind::Binary { l: a, r: b, .. }
        | ExprKind::Logic { l: a, r: b, .. } => {
            f(a);
            f(b);
        }
        ExprKind::Unary { e, .. } | ExprKind::Cast(e) | ExprKind::Is { e, .. } => f(e),
        ExprKind::Cond { c, t, e } => {
            f(c);
            f(t);
            f(e);
        }
        ExprKind::Call { recv, args, .. } => {
            recv.iter_mut().for_each(|r| f(r));
            args.iter_mut().for_each(f);
        }
        ExprKind::New { args, .. }
        | ExprKind::Op(_, args)
        | ExprKind::Concat(args)
        | ExprKind::NewArray(args)
        | ExprKind::Items(args) => args.iter_mut().for_each(f),
        ExprKind::Lambda { body, .. } => s(body),
        ExprKind::Match { subject, arms } => {
            f(subject);
            for arm in arms {
                arm.guard.iter_mut().for_each(&mut *f);
                s(&mut arm.body);
            }
        }
        _ => {}
    }
}
