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
    /// What those failures say, under the same names; `{}` stands for the value they are about, `{text}` for its text.
    #[serde(default)]
    pub messages: std::collections::BTreeMap<String, String>,
    /// What the program can call the classes of plain values: `I32` is a `java.lang.Integer`.
    #[serde(default)]
    pub names: std::collections::BTreeMap<String, String>,
    /// The texts of the files that the program finds by name, by the names it has for them.
    #[serde(default)]
    pub resources: std::collections::BTreeMap<String, String>,
    /// Interfaces of the program's language that containers have too, and what the calls of their methods
    /// are for a container: `iterator/0` of an `Iterable` is `iter`. A function that takes one, by its
    /// class and name, is another function for a container.
    #[serde(default)]
    pub containers: std::collections::BTreeMap<String, std::collections::BTreeMap<String, String>>,
    /// What the program takes on its command line, where it leaves the reading of it to its library.
    #[serde(default)]
    pub command: Option<Command>,
    pub classes: Vec<Class>,
    /// The whole numbers that the source writes in base 16, and never in base 10.
    #[serde(default)]
    pub hex: Vec<i64>,
    /// What the front end left out that no expression stands for: where, and what it is.
    #[serde(default)]
    pub open: Vec<(String, String)>,
}

/// The arguments of a program, which `args.parse` reads and `args.value` finds by their names.
#[derive(Deserialize, Clone, Debug)]
pub struct Command {
    /// What the program says that it is for.
    #[serde(default)]
    pub about: String,
    pub arguments: Vec<Argument>,
}

/// One argument: an option if it has a letter or a word to go by, otherwise known by its place.
#[derive(Deserialize, Clone, Debug)]
pub struct Argument {
    pub name: String,
    /// `I64`, `F64`, `Str`, or `Bool` for an option that is only there or not.
    pub ty: Type,
    #[serde(default)]
    pub short: Option<char>,
    #[serde(default)]
    pub long: Option<String>,
    #[serde(default)]
    pub help: String,
    /// It takes several values, which make a list.
    #[serde(default)]
    pub many: bool,
    /// Nothing says what it is where it is not given.
    #[serde(default)]
    pub optional: bool,
    /// One that takes several values takes at least one.
    #[serde(default)]
    pub required: bool,
    #[serde(default)]
    pub choices: Vec<String>,
    #[serde(default)]
    pub default: Option<Expr>,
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
}

/// How a value that is missing, and what a container holds, is written as text.
#[derive(Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Texts {
    /// `null`, `[a, b]`, `{k=v}`: a text in a container is written as it is.
    #[default]
    Bare,
    /// `None`, `["a", "b"]`, `{"k": 1}`, `(1, 2)`: a container is written as the program would write
    /// it.
    Literal,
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
    /// It only stands for a type that has no counterpart: nothing is known of its objects.
    #[serde(default)]
    pub absent: bool,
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
    /// What the source calls a value of a type that it tests for, where the code has no name for it.
    #[serde(default)]
    pub tests: Vec<Param>,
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
    /// A byte without a sign: this crate finds where a program means one.
    #[serde(skip)]
    U8,
    /// A position or a count, as Rust has them: the program itself says `I32`.
    #[serde(skip)]
    Size,
    Char,
    F32,
    F64,
    Str,
    Null,
    /// Any value: what flows into it says what it is.
    Any,
    /// The position of an element in a list. No language says it of a number: this crate finds it.
    #[serde(skip)]
    Index,
    Builder,
    Random,
    Input,
    /// A class with what its type variables stand for. `Number`, which only tests name, is every number.
    Class(String, Vec<Type>),
    /// A value of a library's own type, by the name that `kinds` has for it.
    Lib(String),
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
    /// What runs beside the rest, and gives a value in the end.
    Task(Box<Type>),
    /// A value that threads take turns with. No language says it: this crate finds it.
    #[serde(skip)]
    Guarded(Box<Type>),
}

impl Type {
    pub fn is_number(&self) -> bool {
        self.is_int() || self.is_float()
    }

    /// Whether it is what a test for a `Number` finds.
    pub fn tests_numbers(&self) -> bool {
        matches!(self, Type::Class(n, _) if n == "Number")
    }

    pub fn is_int(&self) -> bool {
        matches!(self, Type::I8 | Type::U8 | Type::I16 | Type::I32 | Type::I64 | Type::Size)
    }

    pub fn is_float(&self) -> bool {
        matches!(self, Type::F32 | Type::F64)
    }

    pub fn is_prim(&self) -> bool {
        self.is_number() || matches!(self, Type::Bool | Type::Char | Type::Index)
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
            Type::Task(t) => Type::Task(b(t)),
            Type::Guarded(t) => Type::Guarded(b(t)),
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

impl BinOp {
    /// What a comparison of two numbers finds.
    pub fn of(self, a: i64, b: i64) -> Option<bool> {
        Some(match self {
            BinOp::Lt => a < b,
            BinOp::Le => a <= b,
            BinOp::Gt => a > b,
            BinOp::Ge => a >= b,
            BinOp::Eq => a == b,
            BinOp::Ne => a != b,
            _ => return None,
        })
    }

    /// The comparison with its sides the other way round.
    pub fn turned(self) -> Option<BinOp> {
        Some(match self {
            BinOp::Lt => BinOp::Gt,
            BinOp::Le => BinOp::Ge,
            BinOp::Gt => BinOp::Lt,
            BinOp::Ge => BinOp::Le,
            BinOp::Eq | BinOp::Ne => self,
            _ => return None,
        })
    }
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
    /// One of the operations every language's library has: `list.push`, `map.get`, ... The name says
    /// what it works on and what it does; the first operand is what it works on. Those whose name
    /// does not say enough:
    ///
    /// | operation | meaning |
    /// |---|---|
    /// | `todo` | what a program does here that Core has nothing for, by a short text |
    /// | `non_null` | the operand, or the failure `Null` where it is missing |
    /// | `identity` | a number that is the object's own |
    /// | `opt.need` | what an optional value holds, or the failure `Missing` |
    /// | `opt.or` | the optional value, or the one that a function gives where it is empty |
    /// | `array.clone` | a new array of the same elements |
    /// | `list.reversed` | the elements from the last to the first, also of a sorted set |
    /// | `list.at`, `list.put`, `list.take_at`, `str.at` | an element by its position, which counts from the end where it is negative |
    /// | `list.slice`, `str.slice` | the part between two such positions, or as much of it as there is; `slice_by`: each so many |
    /// | `list.take_out`, `list.place_of`, `set.take_out`, `map.take`, `map.at` | what is there, or a failure |
    /// | `list.heap_push`, `list.heap_pop`, `list.heap_make` | a list whose first element is its least |
    /// | `set.common`, `set.union`, `set.without`, `set.either` | a new set from two |
    /// | `or_empty` | what the optional value holds, or the failure that the second operand words |
    /// | `literal` | the text of a value as it is in a container |
    /// | `list.rotate` | moves the elements up by a number of places, those at the end to the front |
    /// | `list.fill` | puts one value in all places |
    /// | `list.disjoint` | whether two containers have no element in common |
    /// | `map.head`, `set.head` | the part before a key; with it, if the third operand is true |
    /// | `map.tail`, `set.tail` | the part from a key on; without it, if the third operand is false |
    /// | `map.range`, `set.range` | the part between two keys; with five operands, each is followed by whether it is in |
    /// | `map.lower_entry`, `map.higher_entry` | the entry next to a key, or none |
    /// | `map.poll_first`, `map.poll_last` | takes the entry at that end out, or none |
    /// | `into.filtering` | collects the elements that pass a test |
    /// | `into.fold` | a start, a function for each element if there are three operands, and one that joins |
    /// | `into.then` | what a function makes of what was collected |
    /// | `str.bytes`, `str.from_bytes` | the UTF-8 of a text, and back; or in the encoding of the name |
    /// | `stream.until_none` | what a function gives, called again and again until it gives nothing |
    /// | `fs.read_text`, `fs.read_bytes` | what a file holds |
    /// | `str.words`, `str.lines`, `str.split_all` | the words of a text, its lines, and its parts around a mark, also those that are empty |
    /// | `str.replace_first` | the text with the first match of a pattern replaced |
    /// | `regex.new` | a pattern of texts, with the sum of its options (`CASE_INSENSITIVE` is 2, `MULTILINE` 8, `DOTALL` 32) if there is a second operand |
    /// | `matcher.new` | what looks through a text for a pattern, step by step, and knows what it found last |
    /// | `matcher.matches`, `matcher.begins`, `matcher.find` | whether the whole text matches, its start, or what comes after the last place found |
    /// | `matcher.group`, `matcher.named`, `matcher.start`, `matcher.end` | a part of what was found, by its number or name, and where it is |
    /// | `matcher.append`, `matcher.append_rest` | puts the text since the last place into a builder, and what comes in the place; the text after the last |
    /// | `str.compare_ignore_case` | the order of two texts, whatever the case of their letters |
    /// | `str.distance`, `str.distance_ignore_case` | how far apart the first characters are that differ, or else the lengths |
    /// | `char.digit`, `char.from_digit` | the value of a digit in a base, or -1; the digit of a value |
    /// | `int.text_radix`, `int.octal` | the digits of a number in a base |
    /// | `int.compare_unsigned`, `int.div_unsigned`, `int.rem_unsigned`, `int.text_unsigned`, `int.widen_unsigned` | the same bits taken as a number without a sign |
    /// | `int.lowest_one`, `int.reverse_bits`, `int.swap_bytes` | the lowest bit that is set; the bits, or the bytes, turned around |
    /// | `math.neg_exact`, `math.abs_exact`, `math.narrow_exact` | the number, or the failure `Arithmetic` where it does not fit |
    /// | `int.parse_unsigned` | the number whose bits, taken without a sign, the text says, in a base if there is a second operand |
    /// | `list.binary_search_range`, `array.sort_range_by` | the same for the part between two positions, which are the second and the third operand |
    /// | `opt.stream` | one element or none |
    /// | `big.shl`, `big.shr`, `big.bit` | a big number moved up or down by a number of bits; whether one of its bits is set |
    /// | `big.quotient`, `big.rest` | the quotient and the rest of a division by a number that is not 0 |
    /// | `big.exact_i32`, `big.exact_i64` | the number, or the failure `Arithmetic` where it does not fit |
    /// | `math.ceil_div` | the quotient, rounded up |
    /// | `math.floor_div`, `math.floor_mod` | the quotient, rounded down, and what is left of it, which has the divisor's sign |
    /// | `int.quotient`, `float.quotient` | the quotient as a float, or a failure where the divisor is 0 |
    /// | `float.in_domain` | the function that the first operand names, or a failure where it has no value |
    /// | `text.laid_out` | a value in a field: what fills it, the side it is on, flags, width, places and form |
    /// | `input.read_all`, `input.read_lines`, `input.read_line` | standard input as a text, as a stream of lines, and its next line or none |
    /// | `out.flush` | nothing: what was printed is there to be seen from here on |
    /// | `sys.args`, `sys.arg`, `sys.arg_count` | what the program was called with, its name first: all of it, one of them, and how many |
    /// | `args.parse`, `args.value` | the arguments that `command` describes, read from the command line or from a list of texts, and one of them by its name |
    /// | `list.partition_point` | how many elements at the start of a sorted list pass the test |
    /// | `stream.cycle` | the elements again and again, without an end |
    /// | `str.lines_whole` | the lines of a text with what ends them |
    /// | `stream.combinations`, `stream.permutations` | every choice of so many elements, each as a list |
    /// | `math.mul_high`, `math.mul_high_unsigned` | the upper half of the product, which has twice as many bits |
    /// | `math.ln_1p`, `math.exp_m1`, `math.mul_add`, `math.copysign`, `math.next_up`, `math.next_down` | the functions of IEEE floats under these names |
    /// | `input.line` | the next line, or none at the end |
    /// | `sys.env` | a variable of the environment, or none |
    /// | `sys.property` | what is known of the machine by a name that Java has for it, or none |
    /// | `sys.gc` | nothing, where nobody has to look for what is not needed any more |
    /// | `thread.name` | what the thread is called that asks |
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

impl Resource {
    /// Making it, and the statements with the closing after them, however they end.
    pub fn around(&self, body: Vec<Stmt>, line: u32) -> [Stmt; 2] {
        let close = match &self.close.kind {
            ExprKind::Op(name, _) if name == "close" => self.close.clone(),
            _ => {
                let op = ExprKind::Op("close".into(), vec![self.close.clone()]);
                Expr { id: 0, ty: Type::Void, line, kind: op }
            }
        };
        let last = vec![Stmt { line, kind: StmtKind::Expr(close) }];
        let init = Some(self.init.clone());
        let kinds = [
            StmtKind::Let { name: self.name.clone(), ty: self.ty.clone(), init },
            StmtKind::Try { resources: Vec::new(), body, catches: Vec::new(), last },
        ];
        kinds.map(|kind| Stmt { line, kind })
    }
}

#[derive(Deserialize, Clone, Debug)]
pub struct Catch {
    pub classes: Vec<String>,
    pub name: String,
    pub ty: Type,
    pub body: Vec<Stmt>,
}

/// A part of a tree: an expression or a statement.
pub enum Part<'a> {
    Expr(&'a Expr),
    Stmt(&'a Stmt),
}

/// Calls `f` on each expression directly in `e`, and `s` on each statement directly in it.
pub fn children<'a>(e: &'a Expr, f: &mut dyn FnMut(&'a Expr), s: &mut dyn FnMut(&'a Stmt)) {
    parts(e, &mut |p| match p {
        Part::Expr(e) => f(e),
        Part::Stmt(t) => s(t),
    });
}

pub fn parts<'a>(e: &'a Expr, f: &mut impl FnMut(Part<'a>)) {
    match &e.kind {
        ExprKind::Field { obj, .. } => f(Part::Expr(obj)),
        ExprKind::Index { array: a, index: b }
        | ExprKind::Assign { target: a, value: b }
        | ExprKind::Update { target: a, value: b, .. }
        | ExprKind::Binary { l: a, r: b, .. }
        | ExprKind::Logic { l: a, r: b, .. } => {
            f(Part::Expr(a));
            f(Part::Expr(b));
        }
        ExprKind::Unary { e, .. } | ExprKind::Cast(e) | ExprKind::Is { e, .. } => f(Part::Expr(e)),
        ExprKind::Cond { c, t, e } => {
            f(Part::Expr(c));
            f(Part::Expr(t));
            f(Part::Expr(e));
        }
        ExprKind::Call { recv, args, .. } => {
            recv.iter().for_each(|r| f(Part::Expr(r)));
            args.iter().for_each(|a| f(Part::Expr(a)));
        }
        ExprKind::New { args, .. }
        | ExprKind::Op(_, args)
        | ExprKind::Concat(args)
        | ExprKind::NewArray(args)
        | ExprKind::Items(args) => args.iter().for_each(|a| f(Part::Expr(a))),
        ExprKind::Lambda { body, .. } => body.iter().for_each(|s| f(Part::Stmt(s))),
        ExprKind::Match { subject, arms } => {
            f(Part::Expr(subject));
            for arm in arms {
                arm.guard.iter().for_each(|g| f(Part::Expr(g)));
                arm.body.iter().for_each(|s| f(Part::Stmt(s)));
            }
        }
        _ => {}
    }
}

/// Calls `f` on each expression directly in `s`, and `g` on each statement directly in it.
pub fn stmt_children<'a>(s: &'a Stmt, f: &mut dyn FnMut(&'a Expr), g: &mut dyn FnMut(&'a Stmt)) {
    stmt_parts(s, &mut |p| match p {
        Part::Expr(e) => f(e),
        Part::Stmt(s) => g(s),
    });
}

pub fn stmt_parts<'a>(s: &'a Stmt, f: &mut impl FnMut(Part<'a>)) {
    let all = |body: &'a [Stmt], f: &mut dyn FnMut(Part<'a>)| body.iter().for_each(|s| f(Part::Stmt(s)));
    match &s.kind {
        StmtKind::Let { init: e, .. } | StmtKind::Return(e) => e.iter().for_each(|e| f(Part::Expr(e))),
        StmtKind::Expr(e) | StmtKind::Throw(e) | StmtKind::Yield(e) => f(Part::Expr(e)),
        StmtKind::If { c, t, e } => {
            f(Part::Expr(c));
            all(t, f);
            all(e, f);
        }
        StmtKind::Loop { cond, update, body, .. } => {
            cond.iter().for_each(|e| f(Part::Expr(e)));
            all(body, f);
            all(update, f);
        }
        StmtKind::Each { over, body, .. } => {
            f(Part::Expr(over));
            all(body, f);
        }
        StmtKind::Block(body) | StmtKind::Labeled { body, .. } => all(body, f),
        StmtKind::Try { resources, body, catches, last } => {
            for r in resources {
                f(Part::Expr(&r.init));
                f(Part::Expr(&r.close));
            }
            all(body, f);
            catches.iter().for_each(|c| all(&c.body, f));
            all(last, f);
        }
        StmtKind::Construct { args, .. } => args.iter().for_each(|e| f(Part::Expr(e))),
        StmtKind::Break(_) | StmtKind::Continue(_) | StmtKind::Fields => {}
    }
}

/// The lists of statements that are right in the statement.
pub fn bodies_mut(s: &mut Stmt) -> Vec<&mut Vec<Stmt>> {
    match &mut s.kind {
        StmtKind::If { t, e, .. } => vec![t, e],
        StmtKind::Loop { body, .. }
        | StmtKind::Each { body, .. }
        | StmtKind::Block(body)
        | StmtKind::Labeled { body, .. } => vec![body],
        StmtKind::Try { body, catches, last, .. } => {
            let mut all = vec![body];
            all.extend(catches.iter_mut().map(|c| &mut c.body));
            all.push(last);
            all
        }
        _ => Vec::new(),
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
    stmt_parts(s, &mut |p| match p {
        Part::Expr(e) => walk_expr(e, f, g),
        Part::Stmt(s) => walk_stmt(s, f, g),
    });
}

pub fn walk_expr<'a>(e: &'a Expr, f: &mut dyn FnMut(&'a Expr), g: &mut dyn FnMut(&'a Stmt)) {
    f(e);
    parts(e, &mut |p| match p {
        Part::Expr(e) => walk_expr(e, f, g),
        Part::Stmt(s) => walk_stmt(s, f, g),
    });
}

/// Rewrites a tree bottom up: `f` gets every expression after its parts have been rewritten.
pub fn rewrite_stmts(body: &mut Vec<Stmt>, f: &mut dyn FnMut(&mut Expr)) {
    for s in body {
        rewrite_stmt(s, f);
    }
}

/// Calls `f` on each expression that the statement itself has, and not those of statements in it.
pub fn own_exprs(s: &mut Stmt, f: &mut dyn FnMut(&mut Expr)) {
    match &mut s.kind {
        StmtKind::Let { init: Some(e), .. }
        | StmtKind::Expr(e)
        | StmtKind::Throw(e)
        | StmtKind::Yield(e)
        | StmtKind::Return(Some(e))
        | StmtKind::If { c: e, .. }
        | StmtKind::Loop { cond: Some(e), .. }
        | StmtKind::Each { over: e, .. } => f(e),
        StmtKind::Try { resources, .. } => resources.iter_mut().for_each(|r| f(&mut r.init)),
        StmtKind::Construct { args, .. } => args.iter_mut().for_each(f),
        _ => {}
    }
}

/// Calls `f` on the bodies of the functions and switches in the statement's own expressions: on each
/// once, and not on those within them.
pub fn inner_bodies(s: &mut Stmt, f: &mut dyn FnMut(&mut Vec<Stmt>)) {
    type Act<'a> = std::cell::RefCell<&'a mut dyn FnMut(&mut Vec<Stmt>)>;
    fn of(e: &mut Expr, f: &Act) {
        children_mut(e, &mut |e| of(e, f), &mut |body| (f.borrow_mut())(body));
    }
    let f = std::cell::RefCell::new(f);
    own_exprs(s, &mut |e| of(e, &f));
}

/// The lists of statements that the statement itself is made of.
pub fn own_bodies(s: &mut Stmt, f: &mut dyn FnMut(&mut Vec<Stmt>)) {
    match &mut s.kind {
        StmtKind::If { t, e, .. } => {
            f(t);
            f(e);
        }
        StmtKind::Loop { update, body, .. } => {
            f(body);
            f(update);
        }
        StmtKind::Each { body, .. } | StmtKind::Block(body) | StmtKind::Labeled { body, .. } => f(body),
        StmtKind::Try { body, catches, last, .. } => {
            f(body);
            catches.iter_mut().for_each(|c| f(&mut c.body));
            f(last);
        }
        _ => {}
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
