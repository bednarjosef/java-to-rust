//! Writes the closed program as Rust, by the plan. Only what `main` leads to is written: a function
//! is written when code that is written calls it.

pub mod added;
pub mod adders;
pub mod alike;
pub mod apart;
mod arguments;
pub mod arms;
pub mod asides;
pub mod assured;
pub mod attempted;
mod bindings;
mod body;
pub mod branches;
mod by_equals;
pub mod cases;
pub mod caught;
pub mod certain;
pub mod chained;
mod chains;
pub mod changed;
mod command;
mod compared;
mod cursors;
pub mod defaulted;
pub mod direct;
pub mod displayed;
pub mod edits;
mod ends;
mod exceptions;
pub mod expr;
pub mod fields;
pub mod first;
pub mod flat;
pub mod function_names;
pub mod gathered;
mod given;
pub mod goes_last;
pub mod guarded;
pub mod guards;
pub mod hashes;
pub mod heads;
mod hidden;
pub mod holders;
pub mod ids;
mod items;
pub mod iterated;
pub mod itself;
mod known;
mod lasting;
pub mod lengths;
mod lent;
mod library;
mod literal;
pub mod locks;
pub mod lone;
pub mod looked;
pub mod lookups;
mod made;
pub mod maker;
pub mod matched;
mod matches;
pub mod maybe;
pub mod methods;
mod moves;
pub mod named;
pub mod narrowed;
mod numbers;
pub mod one_name;
mod opened;
mod ops;
mod orders;
pub mod otherwise;
pub mod outright;
pub mod owned;
pub mod parted;
pub mod parts;
pub mod passes_on;
pub mod peeks;
pub mod pieces;
pub mod placed;
pub mod plainly;
mod present;

mod queues;
pub mod regexes;
mod renewed;
pub mod repeated;
pub mod root;
mod rounds;
mod same;
mod scopes;
pub mod selected;
mod shadows;
pub mod shorter;
mod shown;
mod signed;
mod signs;
pub mod spared;
pub mod spelled;
pub mod stacks;
pub mod steady;
pub mod steps;
mod streams;
pub mod stripped;
pub mod sure;
pub mod syntax;
mod tables;
pub mod tails;
mod text;
mod this;
mod threads;
pub mod through;
pub mod together;
mod tries;
pub mod twins;
pub mod typed;
mod types;
pub mod unbraced;
mod unchanged;
pub mod uncopied;
pub mod unfolded;
pub mod units;
pub mod unlocked;
pub mod unused;
pub mod usual;
pub mod walked;
pub mod which;
pub mod whole;

pub use body::frozen;
pub use expr::{Words, mentions, with};
pub use given::{closing, split};
pub use moves::same_spot;
pub use ops::{adds, same_value, unwrapped};
pub use orders::{THEN, compared as steps_of};
pub use signs::orderly;
pub use text::{Separator, separator, whole_match};
use tries::{Exit, Exits};

use crate::Refusal;
use crate::failures::Failures;
use crate::infer::{Facts, Made, Shape, Ty};
use crate::ir::*;
use crate::left::Place;
use crate::plan::{Decisions, Family, Form, Plan, QueueOrder, Repair, Storage, User};
use crate::specialize::{Closed, MethodKey};
pub use body::diverges;
pub use expr::same_place;
use hashbrown::{HashMap, HashSet};
pub use items::lineage;
use parts::Part;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use together::Start;

/// How a piece of Rust gives its value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// A value of its own.
    Own,
    /// A place that holds the value: it can be read, lent or moved out of.
    Place,
    /// A loan: `&T`, or `&str`.
    Ref,
    /// A loan to change it.
    Mut,
}

/// A piece of Rust. A missing-able one is an `Option` of what `mode` says.
#[derive(Clone, Debug)]
pub struct Val {
    pub code: String,
    pub prec: u8,
    pub mode: Mode,
    pub ty: Ty,
    pub null: bool,
    /// It is in a `Box`, inside of its `Option` if it has one.
    pub boxed: bool,
}

pub const ATOM: u8 = 100;
pub const UNARY: u8 = 90;
pub const AS: u8 = 85;
pub const BLOCK: u8 = 0;

#[derive(Clone, Debug)]
pub struct Local {
    pub rust: String,
    pub mode: Mode,
    pub ty: Ty,
    pub null: bool,
    pub boxed: bool,
    /// The key and the value, for an entry of a map that a loop took apart.
    pub entry: Option<(Box<Local>, Box<Local>)>,
    /// The parts of the tuple, for one that a pattern took apart.
    pub parts: Vec<(usize, Local)>,
    /// The fields of the object, for one that a pattern took apart.
    pub fields: Option<HashMap<String, Local>>,
    /// The parameter it is.
    pub param: Option<usize>,
    /// The parameter it is of a function that is a value, with the kind of that.
    pub given: Option<(u32, usize)>,
    /// A parameter that its callers give away.
    pub owned: bool,
    /// It is a `usize`.
    pub size: bool,
    /// It is never negative.
    pub natural: bool,
    /// It has a value already: assigning it changes it.
    pub declared: bool,
    /// It is an element that a loop could take out of its list.
    pub item: bool,
    /// It is a list of parts of a text that is there as long: a `Vec<&str>`.
    pub strs: bool,
    /// Whether it lends a `String`, which is no `&str` by itself, where that is known.
    pub string: Option<bool>,
    /// It lends the `Vec` of a list that can be missing, as a look-up does, and not its elements.
    pub vec: bool,
    /// It lends an object of a pool: it is not the place of one.
    pub object: bool,
    /// It stands for an element, up to where its container changes.
    pub part: bool,
    /// It is a closure that is only called here and lent to others: nobody keeps it.
    pub closure: bool,
    /// Its name is a loan of the whole `Option`.
    pub lent: bool,
}

impl Local {
    pub fn new(rust: &str, mode: Mode, ty: Ty) -> Local {
        Local {
            rust: rust.to_string(),
            mode,
            ty,
            null: false,
            boxed: false,
            entry: None,
            parts: Vec::new(),
            fields: None,
            param: None,
            given: None,
            owned: false,
            size: false,
            natural: false,
            declared: false,
            item: false,
            strs: false,
            string: None,
            vec: false,
            object: false,
            part: false,
            closure: false,
            lent: false,
        }
    }
}

/// How the object that a method runs on is reached.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum This {
    None,
    /// `&self` or `&mut self`.
    Borrowed,
    /// `self`, copied.
    Copied,
    /// `self`, which the method takes from its caller.
    Taken,
    /// `&self`, of a type that is copied elsewhere.
    Lent,
    /// `self` is an index into the pool.
    Index,
    /// The object that a constructor is finishing, in a local.
    Built,
    /// The same, already in its pool.
    BuiltIndex,
    /// A constructor before the object exists: its fields are locals.
    Fields,
}

/// Where a failure goes from here.
#[derive(Clone, Debug)]
pub enum Around {
    /// A jump out has to run these first.
    Finally(Vec<Stmt>),
    /// The body of a function value: nothing outside sees a jump in it.
    Function,
    /// A closure that gives a `Result`. A jump out of it is what it gives.
    Closure {
        catches: BTreeSet<String>,
        exits: Exits,
    },
    Labeled {
        label: String,
        rust: String,
        used: bool,
    },
    /// `next` is the label of the loop's body, where a `continue` has steps to run after it.
    Loop {
        label: Option<String>,
        rust: String,
        used: bool,
        next: Option<(String, bool)>,
    },
}

/// How a map or a set is held.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum MapKind {
    Tree,
    Hash,
    Linked,
}

/// The names of the functions of a type, or of those that are in none.
#[derive(Clone, Default)]
struct Names {
    taken: HashSet<String>,
    /// The names, by what has them.
    of: HashMap<String, String>,
}

pub struct Gen<'a> {
    pub p: &'a Closed,
    pub f: &'a Facts,
    pub d: &'a mut Decisions,
    pub plan: Arc<Plan>,
    known: Arc<known::Known>,
    /// The names of the classes of each family among one another.
    variants_known: std::cell::RefCell<HashMap<usize, HashMap<String, String>>>,
    pub failures: Arc<Failures>,
    pub errors: BTreeSet<Place>,
    /// What comparing or hashing the objects of a family is refused for.
    refused: HashMap<(usize, &'static str), Vec<Place>>,
    /// The tests an arm still needs, for what its pattern cannot look at.
    pub deeper: Vec<String>,
    /// Whether to leave a mark at each place that has another form to fall back to.
    pub marks: Vec<Repair>,
    mark_of: HashMap<Repair, usize>,
    pub helpers: BTreeSet<&'static str>,
    common: Arc<together::Common>,
    names: HashMap<usize, String>,
    /// The statics that are in a part of what the program shares: the field for that, and what they are
    /// called there.
    shares: HashMap<(String, String), (String, String)>,
    /// The types of those parts, by the fields.
    share_types: BTreeMap<String, String>,
    taken: HashMap<String, Names>,
    /// The functions, by where they go and where they were in the program.
    written: BTreeMap<(items::Section, u32, u32, MethodKey), String>,
    functions: BTreeMap<MethodKey, String>,
    /// The names of the positions that loops have come to, by what each calls the element there.
    counters: HashMap<String, String>,
    /// Implementations of Rust's traits.
    impls: BTreeMap<(usize, &'static str), String>,
    /// The body of `main`, and whether it can fail.
    main: Option<(String, bool)>,
    work: Vec<Wanted>,
    seen: HashSet<Wanted>,
    pub pools: BTreeMap<String, String>,
    /// What the containers in them are called, by their types.
    pool_words: HashMap<String, String>,
    /// The types that say which object of a pool is meant, by what the pool holds.
    ids: BTreeMap<String, String>,
    pub derives: BTreeMap<usize, BTreeSet<&'static str>>,
    pub statics_used: BTreeSet<(String, String)>,
    /// Whether the constant tables that were looked at can be arrays of arrays.
    pub tables: std::cell::RefCell<HashMap<(String, String), bool>>,
    /// Whether a static is a constant, where that has been asked.
    pub constants: std::cell::RefCell<HashMap<(String, String), Option<bool>>>,
    pub held: std::cell::RefCell<HashMap<(String, String), Option<unchanged::Held>>>,
    /// The statics that the first value of another one sets.
    given_at_start: std::cell::OnceCell<HashSet<(String, String)>>,
    /// The names of the statics that are worked out when something first asks for them.
    late: HashSet<String>,
    /// Enums whose constants are listed somewhere.
    pub enum_tables: BTreeSet<usize>,
    /// The exceptions that the program can make or tell apart.
    pub kinds: BTreeSet<String>,
    /// Names for what a comparison found, as an `Ordering`.
    pub signs: HashMap<String, String>,
    /// The text of the next container is that of what is in it from its end.
    pub from_end: bool,
    /// The builder that the next statement empties.
    pub cleared: Option<String>,
    /// The value that the next statement gives all elements of the array that this one makes: the
    /// expression that makes it, the value, and whether the array has it already.
    pub even: Option<(u32, Expr, bool)>,
    /// Which names of a failure's class the program asks for: the short one (false), the whole one.
    pub error_names: BTreeSet<bool>,
    /// The names that the messages of caught failures have where they were taken out of them, and
    /// whether the message can be missing.
    pub messages: HashMap<String, (String, bool)>,
    /// The kinds of failures that the variable of a `catch` can hold.
    pub caught: HashMap<String, Vec<String>>,
    /// Those of these variables that the program has one use for, and once at the most.
    pub asked_once: HashSet<String>,
    /// The program shows the text of a failure, which begins with its class.
    pub errors_shown: bool,
    /// The expressions being written, and which failures of each have a form that was chosen for
    /// what sees them.
    doing: Vec<u32>,
    chosen: std::cell::RefCell<HashSet<(u32, String)>>,
    /// Where what each method lends comes from, once it has been found.
    sources: std::cell::RefCell<HashMap<MethodKey, lasting::Sources>>,
    begun: HashSet<MethodKey>,
    /// Places that the condition at hand has shown to be there.
    there: Vec<Expr>,
    /// Whether the operation at hand has been tested for a part that is not there.
    pub ranged: bool,
    /// Exceptions whose message the program can see: the classes that it asks for theirs.
    pub told: BTreeSet<String>,
    /// Whether some failure ends the program.
    pub panics: bool,
    /// Whether it asks for one of its files by a name that only a run tells.
    pub asks: bool,
    /// Something takes several elements at a time, as the crate `itertools` does.
    pub itertools: bool,
    /// Whether something catches what the machine raises.
    pub guards: bool,

    // the function being written
    method: MethodKey,
    group: MethodKey,
    locals: HashMap<String, Local>,
    /// Locals that a test has shown to be there, as they are called since.
    narrow: HashMap<String, Local>,
    /// The same for fields.
    aliases: Vec<(Expr, Local)>,
    /// Sums and the like of a big number and a literal, as they are written.
    loose: BTreeSet<String>,
    this: This,
    this_class: String,
    /// The classes of what the operation that is written looks for in a container, as the program has
    /// them: several kinds of objects can be of one type in Rust.
    looked_for: Vec<String>,
    ret: body::Ret,
    around: Vec<Around>,
    /// The locals of the scope of threads that is being written.
    inside: HashSet<String>,
    /// The matches around that give a value: the label, whether it is used, the type, and how much
    /// is around the match.
    yields: Vec<(String, bool, Ty, usize)>,
    /// Texts whose characters a loop walks: the text, the position, and the character there.
    chars: Vec<(Expr, String, Local)>,
    /// What the counters of the loops around keep to.
    limits: Vec<numbers::Limit>,
    line: u32,
    temps: u32,
    /// Fields of the object under construction that have their value, as locals.
    built: HashMap<String, Local>,
    /// Whether something changes the object under construction.
    this_changed: bool,
    /// The functions that are called like something in the support library.
    like_helpers: BTreeSet<String>,
    /// Whether the program compares exceptions.
    kinds_compared: bool,
    names_used: HashSet<String>,
    /// The parameters that lend what the method made itself, each with the local that keeps it, and
    /// whether that one gets several values.
    homes: Vec<(String, String, bool)>,
    /// The classes whose empty object is being written.
    without: Vec<String>,
    /// The two sides of the last comparison that was written, if they can be copied, and its code.
    compared: Option<(String, String, String)>,
    /// How many failures have been handed on as the `Result` that they were in.
    handed: usize,
    /// Whether a new function has to say its type, as nothing around it does.
    names_functions: bool,
    /// The next function that is written is what a local begins with: nothing else says its type.
    alone: bool,
    /// The function that is written next goes straight to a call, which says what it takes.
    given_away: bool,
    /// The next closure is the first of several that get their type from it.
    first_given: bool,
    /// The program can print many lines: they are written many at a time.
    buffered: bool,
    /// The locals that the parts of a text after the one at hand give other values.
    given_later: HashSet<String>,
    /// The sorted copies that need no more than loans of what they sort.
    lent_copies: HashSet<ExprId>,
    /// The types that wrap the elements of queues, by the element and the order.
    queued: BTreeMap<(String, QueueOrder), String>,
    /// The order of a queue is written: what its elements are compared by comes along with them.
    queues_order: bool,
    /// The elements of which streams around here make streams of their own.
    flattened: Vec<String>,
    /// A step of the stream that is written now changes the world.
    beside: bool,
    /// Whether what is written now is all of a statement, so that others can go before it.
    top: bool,
    /// Those statements.
    pre: String,
    /// What comes after the statement, where something can.
    post: Option<String>,
    /// The locals that the method reads, and how often it assigns each.
    reads: HashSet<String>,
    /// The functions that it calls: what a pattern names is not called the same.
    called: HashSet<String>,
    assignments: HashMap<String, usize>,
    /// The kind of function value whose body is being written.
    function: Option<u32>,
    /// Whether the elements of the stream at hand are pairs of loans.
    pair: bool,
    /// How the parts of those elements come, if they are tuples that are made on the way.
    parts: Vec<Part>,
    /// Places that are given their next value before anything looks at them again: what the
    /// statement at hand reads of them, it can move out.
    emptied: Vec<Expr>,
    /// The new arrays that something is asked of at once: no place says their type.
    untold: HashSet<u32>,
    /// The array that the copy at hand is of, if it is given up right after that.
    given_up: Option<Expr>,
    /// What is read once of an object that a name took out of its place: it moves out of it.
    parting: HashSet<ExprId>,
    /// The places, by where they are given nothing, whose value a name took out before.
    vacated: HashSet<ExprId>,
    /// The places that the statement at hand takes the value out of, and how that is written.
    took: Vec<(Expr, String)>,
    /// The iterators that the method walks by hand.
    cursors: HashMap<String, cursors::Cursor>,
    /// What the loop that is written next is for, and the value that it was written as.
    goal: Option<chains::Goal>,
    /// The loop that is written next is of use only as such a value.
    asking: bool,
    worth: Option<chains::Worth>,
    /// The value of a local that gets its name from the test for whether there is one.
    offered: Option<(String, Val)>,
}

/// What the type of the places in a pool can do.
const ID_DERIVES: &str = "Clone, Copy, PartialEq, Eq, Hash";

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Wanted {
    Method(MethodKey),
    /// The method that finds an object's class and runs that class's own.
    Dispatch(String, String),
    /// Reads a field that only some classes of an enum have.
    Accessor(String, String),
    /// The field, to change what it holds.
    MutAccessor(String, String),
    /// The struct with what one kind of objects has, and whether it is changed.
    Part(String, bool),
    Display(usize),
    Order(usize),
    Equal(usize),
    Hash(usize),
    HashCode(usize),
    /// The name of an object's class: in full or its last part.
    ClassName(usize, bool),
}

pub fn snake(name: &str) -> String {
    let mut out = String::new();
    let chars: Vec<char> = name.chars().collect();
    for (i, c) in chars.iter().enumerate() {
        if c.is_uppercase() {
            let after_lower = i > 0 && (chars[i - 1].is_lowercase() || chars[i - 1].is_ascii_digit());
            let before_lower =
                i > 0 && chars[i - 1].is_uppercase() && chars.get(i + 1).is_some_and(|n| n.is_lowercase());
            if (after_lower || before_lower) && !out.ends_with('_') {
                out.push('_');
            }
            out.extend(c.to_lowercase());
        } else if c.is_alphanumeric() || *c == '_' {
            out.push(*c);
        }
    }
    let out = out.trim_start_matches('_').to_string();
    match out.as_str() {
        "" => "unnamed".into(),
        "type" => "kind".into(),
        "move" => "mv".into(),
        "in" => "input".into(),
        "ref" => "reference".into(),
        "match" => "matched".into(),
        "mod" => "module".into(),
        "fn" => "function".into(),
        "use" => "usage".into(),
        "self" => "this_".into(),
        "as" | "break" | "const" | "continue" | "crate" | "else" | "enum" | "extern" | "false" | "for"
        | "if" | "impl" | "let" | "loop" | "mut" | "pub" | "return" | "static" | "struct" | "super"
        | "trait" | "true" | "unsafe" | "where" | "while" | "async" | "await" | "dyn" | "box" | "final"
        | "macro" | "override" | "priv" | "typeof" | "unsized" | "virtual" | "yield" | "try" | "gen"
        | "world" => format!("{out}_"),
        _ if out.starts_with(|c: char| c.is_ascii_digit()) => format!("n{out}"),
        _ => out,
    }
}

/// The words of a type, as a name in snake case: `vec_i32`.
fn words_of(ty: &str) -> String {
    let words = snake(&ty.replace(['<', '>', ',', ' ', '&', '\''], "_"));
    words.split('_').filter(|w| !w.is_empty()).collect::<Vec<_>>().join("_")
}

/// The words for what the type variables of a class stand for: `StringInt` for `Table<Str,I32>`.
pub fn arguments(name: &str) -> String {
    let inside = name.split_once('<').map_or("", |x| x.1);
    inside
        .split(|c: char| !c.is_alphanumeric() && !"._$".contains(c))
        .map(|w| w.rsplit(['.', '$']).next().unwrap_or(w))
        .filter(|w| w.len() > 1 && *w != "Boxed")
        .map(|w| match w {
            "Str" => "String".to_string(),
            "I32" => "Int".to_string(),
            "I64" => "Long".to_string(),
            "F64" => "Double".to_string(),
            _ => camel(w),
        })
        .collect()
}

pub fn camel(name: &str) -> String {
    let shouted = name.chars().all(|c| !c.is_lowercase());
    let mut out = String::new();
    for word in name.split(|c: char| !c.is_alphanumeric()) {
        let mut chars = word.chars();
        if let Some(c) = chars.next() {
            // `JDK1_2` is no `JDK12`.
            if c.is_ascii_digit() && out.ends_with(|c: char| c.is_ascii_digit()) {
                out.push('_');
            }
            out.extend(c.to_uppercase());
            if shouted {
                out.extend(chars.flat_map(char::to_lowercase));
            } else {
                out.extend(chars);
            }
        }
    }
    match out.as_str() {
        // A word of Rust's own.
        "Self" => "Itself".to_string(),
        text if text.is_empty() || text.starts_with(|c: char| c.is_ascii_digit()) => format!("N{out}"),
        _ => out,
    }
}

pub fn shout(name: &str) -> String {
    if name.chars().all(|c| !c.is_lowercase()) {
        name.to_string()
    } else {
        snake(name).trim_end_matches('_').to_uppercase()
    }
}

/// Names of types that Rust programs take for granted, and of traits: where a type is called like one
/// of these, its methods are not found.
pub const TAKEN: [&str; 32] = [
    "Box", "Vec", "String", "Option", "Some", "None", "Result", "Ok", "Err", "Rc", "HashMap", "HashSet",
    "BTreeMap", "BTreeSet", "VecDeque", "World", "Error", "Self", "Ordering", "Default", "Iterator",
    "ToString", "Clone", "Eq", "Ord", "From", "Into", "Extend", "Drop", "Fn", "FnMut", "FnOnce",
];

impl<'a> Gen<'a> {
    pub fn new(p: &'a Closed, f: &'a Facts, d: &'a mut Decisions) -> Gen<'a> {
        let start = Start::new(p, f, d);
        Gen::from(p, f, d, &start)
    }

    fn from(p: &'a Closed, f: &'a Facts, d: &'a mut Decisions, start: &Start) -> Gen<'a> {
        Gen {
            p,
            f,
            d,
            plan: start.plan.clone(),
            known: start.known.clone(),
            variants_known: std::cell::RefCell::default(),
            failures: start.failures.clone(),
            errors: BTreeSet::new(),
            refused: HashMap::new(),
            deeper: Vec::new(),
            marks: Vec::new(),
            mark_of: HashMap::new(),
            helpers: BTreeSet::new(),
            common: start.common.clone(),
            names: start.names.families.clone(),
            shares: start.names.shares.clone(),
            share_types: start.names.share_types.clone(),
            taken: start.names.taken.clone(),
            written: BTreeMap::new(),
            functions: BTreeMap::new(),
            counters: HashMap::new(),
            impls: BTreeMap::new(),
            main: None,
            work: Vec::new(),
            seen: HashSet::new(),
            pools: BTreeMap::new(),
            pool_words: HashMap::new(),
            ids: BTreeMap::new(),
            derives: BTreeMap::new(),
            statics_used: BTreeSet::new(),
            tables: Default::default(),
            constants: Default::default(),
            held: Default::default(),
            given_at_start: std::cell::OnceCell::new(),
            late: HashSet::new(),
            enum_tables: BTreeSet::new(),
            kinds: BTreeSet::new(),
            signs: HashMap::new(),
            from_end: false,
            cleared: None,
            even: None,
            error_names: BTreeSet::new(),
            errors_shown: false,
            messages: HashMap::new(),
            caught: HashMap::new(),
            asked_once: HashSet::new(),
            doing: Vec::new(),
            chosen: Default::default(),
            sources: Default::default(),
            begun: Default::default(),
            there: Vec::new(),
            ranged: false,
            told: start.told.clone(),
            panics: false,
            asks: false,
            itertools: false,
            guards: false,
            method: MethodKey::default(),
            group: MethodKey::default(),
            locals: HashMap::new(),
            narrow: HashMap::new(),
            aliases: Vec::new(),
            loose: BTreeSet::new(),
            this: This::None,
            this_class: String::new(),
            looked_for: Vec::new(),
            ret: body::Ret::Nothing,
            around: Vec::new(),
            inside: HashSet::new(),
            yields: Vec::new(),
            chars: Vec::new(),
            limits: Vec::new(),
            line: 0,
            temps: 0,
            built: HashMap::new(),
            this_changed: false,
            names_used: HashSet::new(),
            homes: Vec::new(),
            without: Vec::new(),
            compared: None,
            like_helpers: BTreeSet::new(),
            kinds_compared: false,
            handed: 0,
            alone: false,
            given_away: false,
            first_given: false,
            names_functions: false,
            buffered: start.buffered,
            given_later: HashSet::new(),
            lent_copies: HashSet::new(),
            queued: BTreeMap::new(),
            queues_order: false,
            flattened: Vec::new(),
            beside: false,
            top: false,
            pre: String::new(),
            post: None,
            reads: HashSet::new(),
            called: HashSet::new(),
            assignments: HashMap::new(),
            function: None,
            pair: false,
            parts: Vec::new(),
            cursors: HashMap::new(),
            goal: None,
            asking: false,
            worth: None,
            offered: None,
            emptied: Vec::new(),
            untold: HashSet::new(),
            given_up: None,
            parting: HashSet::new(),
            vacated: HashSet::new(),
            took: Vec::new(),
        }
    }

    /// Names the parts of what the program shares after the objects that they were.
    fn name_shares(&mut self) {
        let mut parts: Vec<_> = crate::only::parts(self.p).into_iter().collect();
        parts.sort();
        if parts.is_empty() {
            return;
        }
        let left = crate::only::left(self.p);
        for (key, (of, field)) in parts {
            let short = self.p.classes[&of].short.clone();
            let part = self.function_name("statics", &of, &snake(&short), "part");
            let own = self.function_name(&format!("in {part}"), &format!("{key:?}"), &snake(&field), "other");
            if !self.share_types.contains_key(&part) {
                let family = self.plan.family_of.get(&of).and_then(|i| self.names.get(i));
                let mut name = family.cloned().unwrap_or_else(|| camel(&short));
                let other = TAKEN.contains(&name.as_str()) || self.names.values().any(|n| *n == name);
                if family.is_none() && other || left.contains(&of) {
                    name.push_str("State");
                }
                self.share_types.insert(part.clone(), name);
            }
            self.shares.insert(key, (part, own));
        }
    }

    fn name_families(&mut self) {
        let mut used: HashMap<String, usize> = HashMap::new();
        let mut order: Vec<usize> = (0..self.plan.families.len()).collect();
        order.retain(|i| !self.plan.families[*i].members.is_empty());
        order.sort_by_key(|i| self.p.classes[&self.plan.families[*i].name].order());
        let library: Vec<&str> = [
            ("Json", &["Value"][..]),
            ("Path", &["Path", "PathBuf"][..]),
            ("Big", &["BigInt"][..]),
            ("Uuid", &["Uuid"][..]),
            ("Pattern", &["Captures", "Match", "Regex"][..]),
        ]
        .into_iter()
        .filter(|(kind, _)| self.f.uses_library(kind))
        .flat_map(|(_, names)| names.iter().copied())
        .collect();
        for i in order {
            let family = &self.plan.families[i];
            let class = &self.p.classes[&family.name];
            let base = camel(&class.short);
            let taken = |name: &String| TAKEN.contains(&name.as_str()) || library.contains(&name.as_str());
            let mut name = base.clone();
            if taken(&name) || used.contains_key(&name) {
                name = format!("{base}{}", arguments(&family.name));
            }
            if taken(&name) || used.contains_key(&name) {
                // The class around it tells two of the same name apart.
                let around = family
                    .name
                    .split('<')
                    .next()
                    .unwrap_or("")
                    .rsplit('.')
                    .nth(1)
                    .unwrap_or("The")
                    .to_string();
                name = format!("{}{name}", camel(&around));
            }
            let mut n = 2;
            while taken(&name) || used.contains_key(&name) {
                name = format!("{base}{n}");
                n += 1;
            }
            used.insert(name.clone(), i);
            self.names.insert(i, name);
        }
    }

    /// Takes the decision, and says to someone who wants the explanations what gets several holders here.
    pub fn repair(&mut self, r: Repair) {
        let pools = matches!(r, Repair::Pool(_) | Repair::PoolNode(_) | Repair::Several(_));
        if pools && !self.d.has(&r) {
            let what = match &r {
                Repair::PoolNode(node) | Repair::Several(node) => self.f.places_of(*node),
                r => format!("{r:?}"),
            };
            let place = self.p.place_in(&self.method, self.line);
            crate::explained(&format!(
                "several holders: {what}, {place}, in {}.{}",
                self.method.0, self.method.1
            ));
        }
        self.d.repair(r);
    }

    pub fn error(&mut self, what: impl Into<String>) -> String {
        self.error_in(what, vec![self.method.clone()])
    }

    /// One that is gone if the records say themselves what is equal to them.
    pub fn error_for(&mut self, what: impl Into<String>, records: Vec<String>) {
        let before = std::mem::take(&mut self.errors);
        self.error(what);
        let errors = std::mem::replace(&mut self.errors, before);
        self.errors.extend(errors.into_iter().map(|e| Place { records: records.clone(), ..e }));
    }

    /// One that is gone only when all of the methods are left open.
    pub fn error_in(&mut self, what: impl Into<String>, methods: Vec<MethodKey>) -> String {
        let place = if self.line > 0 {
            format!("{}: ", self.p.place_in(&self.method, self.line))
        } else {
            String::new()
        };
        let what = what.into();
        let text = format!("{place}{what}");
        self.errors.insert(Place { text, what, methods, line: self.line, records: Vec::new() });
        "unreachable!()".to_string()
    }

    /// Writes the marks that lead rustc's complaints back to a decision. A `!` after its number
    /// says that the decision only answers complaints about just what follows the mark.
    pub fn mark(&mut self, r: Repair) -> String {
        if self.d.has(&r) {
            return String::new();
        }
        let next = self.marks.len();
        let n = *self.mark_of.entry(r.clone()).or_insert(next);
        if n == next {
            self.marks.push(r);
        }
        format!("/*~{n}~*/")
    }

    pub fn family_index(&self, class: &str) -> usize {
        self.plan.family_of[class]
    }

    pub fn family(&self, class: &str) -> &Family {
        self.plan.family(class)
    }

    /// The Rust type of a class's objects, not of references to them.
    pub fn type_name(&self, class: &str) -> String {
        if self.is_exception(class) {
            return self.error_type().to_string();
        }
        // No object of the class is ever made: a type that has no values.
        self.names.get(&self.family_index(class)).cloned().unwrap_or_else(|| "Infallible".to_string())
    }

    pub fn is_exception(&self, class: &str) -> bool {
        self.p.classes.get(class).is_some_and(|c| c.kind == ClassKind::Exception)
    }

    pub fn pooled(&self, class: &str) -> bool {
        self.family(class).storage == Storage::Pooled
    }

    /// The name that a method shares with those it overrides: decisions are theirs together.
    pub fn group_of(&self, k: &MethodKey) -> MethodKey {
        group_of(self.p, &self.plan, k)
    }

    /// A name for a local that hides nothing.
    pub fn local_name(&mut self, core: &str) -> String {
        let name = snake(core.split('#').next().unwrap_or(core));
        if name == "it" && self.is_sought(core) { "x".to_string() } else { name }
    }

    /// Whether something looks for what the local has: Rust's `|it| *it == x` has an `it` of its own.
    fn is_sought(&self, core: &str) -> bool {
        const LOOKS: [&str; 7] = ["has", "index_of", "position", "remove", "retain", "frequency", "map.get"];
        let Some(body) = self.p.methods.get(&self.method).and_then(|m| m.body.as_ref()) else { return false };
        let mut found = false;
        let mut see = |e: &Expr| {
            if let ExprKind::Op(name, args) = &e.kind
                && LOOKS.iter().any(|l| name.contains(l))
            {
                found |= args.iter().skip(1).any(|a| body::mentions_local(a, core));
            }
        };
        walk(body, &mut see, &mut |_| {});
        found
    }

    pub fn is_copy(&self, t: Ty) -> bool {
        self.plan.is_copy(self.f, self.d, t)
    }

    /// Whether a second copy of the value would mean the same as the value.
    pub fn is_value(&self, t: Ty) -> bool {
        self.plan.is_value(self.f, self.d, t, 0)
    }

    pub fn is_container(&self, t: Ty) -> bool {
        matches!(self.f.shape(t), Shape::Array | Shape::List | Shape::Deque | Shape::Set | Shape::Map)
    }

    /// Whether values of the kind of `t`, other than objects, are in a pool of the world.
    pub fn pooled_node(&self, t: Ty) -> bool {
        let alone = matches!(self.f.shape(t), Shape::Builder | Shape::Random | Shape::Input | Shape::Lines);
        (alone || self.is_container(t)) && self.d.has(&Repair::PoolNode(self.f.root(t.node)))
    }

    /// This function reads the world, or changes it.
    pub fn world(&mut self, level: u8) {
        self.d.changed |= match self.function {
            Some(node) => self.d.fn_world.raise(&node, level),
            None => self.d.world.raise(&self.group, level),
        };
    }

    pub fn world_of(&self, k: &MethodKey) -> u8 {
        let group = self.group_of(k);
        let level = self.d.world.get(&group).copied().unwrap_or(0);
        self.calls(User::Method(group));
        level
    }

    /// The same for the functions in values of the kind; `None` where they do without it.
    pub fn world_of_functions(&self, node: u32) -> Option<u8> {
        self.calls(User::Function(node));
        self.d.fn_world.get(&node).copied()
    }

    fn calls(&self, what: User) {
        let from = self.function.map_or_else(|| User::Method(self.group.clone()), User::Function);
        self.d.calls.borrow_mut().insert((from, what));
    }

    /// What the containers of a type that are in a pool are called, in small letters.
    fn words_for(&self, ty: &str) -> String {
        self.pool_words.get(ty).cloned().unwrap_or_else(|| words_of(ty))
    }

    /// Names the pools of containers as the program does: by the methods that give them, the fields
    /// that keep them, and the locals that name them.
    fn name_pools(&mut self) {
        let mut places: Vec<(u32, String, Ty)> = Vec::new();
        let short = |k: &MethodKey| k.1.split(['/', '<']).next().unwrap_or_default().to_string();
        places.extend(self.f.returns.iter().map(|(k, t)| (5, short(k), *t)));
        places.extend(self.f.fields.iter().map(|((_, n), t)| (2, n.clone(), *t)));
        places.extend(self.f.statics.iter().map(|((_, n), t)| (2, n.clone(), *t)));
        places.extend(self.f.locals.iter().map(|((_, n), t)| (2, n.clone(), *t)));
        let named = |t: Ty| self.is_container(t) || *self.f.shape(t) == Shape::Builder;
        places.retain(|p| named(p.2) && self.pooled_node(p.2));
        places.sort_by(|a, b| (&a.1, a.2.node).cmp(&(&b.1, b.2.node)));
        fn depth(f: &Facts, t: Ty, left: u8) -> u8 {
            let inner = f.node(t).args.iter().map(|a| if left == 0 { 0 } else { depth(f, *a, left - 1) });
            1 + inner.max().unwrap_or(0)
        }
        // The types of those that hold others name the types of these.
        for level in 1..=8 {
            let mut votes: BTreeMap<String, BTreeMap<String, u32>> = BTreeMap::new();
            for (weight, name, t) in places.iter().filter(|p| depth(self.f, p.2, 7) == level) {
                let name = snake(name.split('#').next().unwrap_or(name));
                let short = ["get_", "find_", "new_"].iter().find_map(|w| name.strip_prefix(w));
                let name = short.unwrap_or(&name).trim_end_matches('_');
                let vague = ["list", "map", "set", "array", "values", "result", "value", "this"];
                if name.len() > 2 && !vague.contains(&name) {
                    let ty = self.container_ty(*t);
                    *votes.entry(ty).or_default().entry(name.to_string()).or_default() += weight;
                }
            }
            for (ty, names) in votes {
                let best = names.into_iter().max_by_key(|(n, v)| (*v, std::cmp::Reverse(n.clone())));
                self.pool_words.extend(best.map(|(n, _)| (ty, n)));
            }
        }
        // Only those that the program then uses are in the world.
        self.pools.clear();
        self.ids.clear();
    }

    /// The field of the world that holds the objects of a type.
    pub fn pool(&mut self, ty: &str) -> String {
        if let Some(n) = self.pools.get(ty) {
            return n.clone();
        }
        let words = self.words_for(ty);
        let one = ["ss", "us", "is", "as"].iter().any(|end| words.ends_with(end));
        // What a class is called can be many already: `HitPoints`, `UnitData`.
        let mut name = if words.ends_with('s') && !one || words.ends_with("data") {
            words
        } else if words.ends_with('s') || words.ends_with("sh") || words.ends_with('x') {
            format!("{words}es")
        } else if words.ends_with('y') && !words.ends_with("ay") && !words.ends_with("ey") {
            format!("{}ies", &words[..words.len() - 1])
        } else {
            format!("{words}s")
        };
        // The program's own statics are beside it.
        if self.common.statics.contains(&name) {
            name.insert_str(0, "all_");
        }
        while self.pools.values().any(|v| *v == name) {
            name.push('_');
        }
        self.pools.insert(ty.to_string(), name.clone());
        name
    }

    /// The type that says which object of a pool is meant: `NodeId`.
    pub fn id_name(&mut self, ty: &str) -> String {
        self.pool(ty);
        if let Some(n) = self.ids.get(ty) {
            return n.clone();
        }
        // A type that is no name, such as `[i32; 2]`, is called what the program calls such objects.
        let named = ty.chars().all(|c| c.is_alphanumeric() || c == '_');
        let base = if named { ty.to_string() } else { camel(&self.words_for(ty)) };
        let taken = |n: &String| self.names.values().chain(self.ids.values()).any(|v| v == n);
        let mut name = format!("{base}Id");
        while taken(&name) {
            name = format!("{name}x");
        }
        self.ids.insert(ty.to_string(), name.clone());
        name
    }

    /// The object of a pool that `index` says.
    pub fn slot(pool: &str, index: &str, prec: u8) -> String {
        let index = index.strip_prefix('*').filter(|_| prec == UNARY).unwrap_or(index);
        let prec = if prec == UNARY && !index.starts_with(['&', '*', '-', '!']) { ATOM } else { prec };
        format!("world.{pool}[{}.0]", expr::tight(index, prec, ATOM))
    }

    /// The same where the index may be what a function gives that changes the world: that runs
    /// before the pool is lent.
    pub fn made_slot(&mut self, pool: &str, index: &str, prec: u8) -> String {
        if !index.ends_with(", world)") && !index.ends_with("(world)") {
            return Self::slot(pool, index, prec);
        }
        let name = self.free_name("made");
        format!("{{ let {name} = {index}; &world.{pool}[{name}.0] }}")
    }

    /// What puts an object into the pool of its type, and the place that it has there then.
    pub fn add_to_pool(&mut self, ty: &str, object: &str) -> (String, String) {
        let (pool, id) = (self.pool(ty), self.id_name(ty));
        (format!("world.{pool}.push({object});\n"), format!("{id}(world.{pool}.len() - 1)"))
    }

    /// The declaration of a pool's `NodeId`.
    pub fn id_type(&self, ty: &str) -> String {
        let Some(id) = self.ids.get(ty) else { return String::new() };
        format!("#[derive({ID_DERIVES})]\nstruct {id}(usize);\n\n")
    }

    // ---- types

    /// The type of a value of its own.
    pub fn ty(&mut self, t: Ty) -> String {
        self.ty_with(t, self.f.null(t))
    }

    pub fn ty_with(&mut self, t: Ty, null: bool) -> String {
        let inner = self.ty_there(t);
        if self.in_box(t, null) {
            return format!("Option<{}<{inner}>>", self.pointer_to(t));
        }
        if null { format!("Option<{inner}>") } else { inner }
    }

    /// The type of the container itself, wherever it is kept.
    pub fn container_ty(&mut self, t: Ty) -> String {
        let n = self.f.node(t).clone();
        let args: Vec<String> = n.args.iter().map(|a| self.ty(*a)).collect();
        match n.shape {
            Shape::Random | Shape::Input | Shape::Lines => {
                let name = match n.shape {
                    Shape::Random => "Random",
                    Shape::Lines => return "Lines<'_>".to_string(),
                    _ => "Input",
                };
                self.helpers.insert(name);
                name.to_string()
            }
            Shape::Builder => "String".to_string(),
            Shape::Array | Shape::List => match self.f.length(t) {
                Some(n) => format!("[{}; {n}]", args[0]),
                None => format!("Vec<{}>", args[0]),
            },
            Shape::Deque if n.made.contains(&Made::Heap) => match self.queue_of(t).as_str() {
                "" => format!("BinaryHeap<{}>", args[0]),
                "Reverse" => format!("BinaryHeap<Reverse<{}>>", args[0]),
                wrap => format!("BinaryHeap<{wrap}>"),
            },
            Shape::Deque => format!("VecDeque<{}>", args[0]),
            Shape::Map | Shape::Set => {
                let map = n.shape == Shape::Map;
                if self.by_equals(t).is_some() {
                    let name = self.equal_container(map);
                    return format!("{name}<{}>", args.join(", "));
                }
                let name = match (self.map_kind(t), map) {
                    (MapKind::Tree, true) => "BTreeMap",
                    (MapKind::Tree, false) => "BTreeSet",
                    (MapKind::Hash, true) => "HashMap",
                    (MapKind::Hash, false) => "HashSet",
                    (MapKind::Linked, true) => "IndexMap",
                    (MapKind::Linked, false) => "IndexSet",
                };
                format!("{name}<{}>", args.join(", "))
            }
            _ => unreachable!("a container"),
        }
    }

    /// Which map a map is: one of Rust's hash maps, unless something can tell that its keys are
    /// sorted, or in the order in which they came.
    pub fn map_kind(&mut self, t: Ty) -> MapKind {
        let n = self.f.node(t);
        if n.made.contains(&Made::Tree) {
            if n.by {
                self.error("a sorted map or set with an order of its own");
            }
            if n.ordered && n.made.contains(&Made::Linked) {
                self.error("one variable that holds both a sorted map and one in insertion order");
            }
            return MapKind::Tree;
        }
        if n.ordered && n.made.contains(&Made::Linked) { MapKind::Linked } else { MapKind::Hash }
    }

    pub fn ty_there(&mut self, t: Ty) -> String {
        let n = self.f.node(t).clone();
        match &n.shape {
            Shape::Prim(p) => prim(p).to_string(),
            Shape::Void | Shape::Unknown => "()".to_string(),
            Shape::Str => if self.f.dynamic(t) { "String" } else { "&'static str" }.to_string(),
            Shape::Lib(name) => match crate::kinds::kind(name) {
                Some(kind) if self.d.has(&Repair::Several(self.f.root(t.node))) => {
                    format!("Arc<{}>", kind.owned)
                }
                Some(kind) => kind.owned.to_string(),
                None => self.error(format!("the type {name}")),
            },
            Shape::Class(c) => {
                let name = self.type_name(c);
                if self.is_exception(c) {
                    self.helpers.insert("Error");
                }
                if self.pooled(c) {
                    self.id_name(&name)
                } else if self.is_shared(c) {
                    format!("Rc<{name}>")
                } else if self.plan.holds_loan(c) {
                    format!("{name}<'_>")
                } else {
                    name
                }
            }
            Shape::Array
            | Shape::List
            | Shape::Deque
            | Shape::Set
            | Shape::Map
            | Shape::Builder
            | Shape::Random
            | Shape::Input
            | Shape::Lines => {
                let inner = self.container_ty(t);
                if self.pooled_node(t) { self.id_name(&inner) } else { inner }
            }
            Shape::Entry => {
                let parts: Vec<String> = n.args.iter().map(|a| self.ty(*a)).collect();
                if let [one] = &parts[..] { format!("({one},)") } else { format!("({})", parts.join(", ")) }
            }
            Shape::Opt => format!("Option<{}>", self.ty_there(n.args[0])),
            Shape::Fn if self.f.is_pointer(t) => self.function_ty(t).replacen("dyn Fn(", "fn(", 1),
            Shape::Fn => format!("Rc<{}>", self.function_ty(t)),
            Shape::Iter => "usize".to_string(),
            Shape::Guarded => {
                let guarded = format!("Mutex<{}>", self.ty(n.args[0]));
                let several = self.d.has(&Repair::Several(self.f.root(t.node)));
                if several { format!("Arc<{guarded}>") } else { guarded }
            }
            // Only what is in a scope has one, and its type goes without saying.
            Shape::Task => "_".to_string(),
            Shape::Stream | Shape::Collector => self.error("a stream kept in a variable"),
        }
    }

    /// Whether functions of the type change what they capture.
    pub fn changing(&self, t: Ty) -> bool {
        self.d.has(&Repair::Changing(self.f.root(t.node)))
    }

    pub fn function_ty(&mut self, t: Ty) -> String {
        let args = self.f.node(t).args.clone();
        let (ret, params) = args.split_last().expect("a function has a result");
        let node = self.f.root(t.node);
        let changed = |i| self.d.mutable_given.contains(&(node, i));
        let changed: Vec<bool> = (0..params.len()).map(changed).collect();
        let params: Vec<String> = params.iter().zip(changed).map(|(p, c)| self.param_ty(*p, c)).collect();
        let nothing = *self.f.shape(*ret) == Shape::Void;
        let ret = if nothing { "()".to_string() } else { self.ty(*ret) };
        let ret = if self.function_fails(self.f.root(t.node)) {
            self.helpers.insert("Error");
            format!(" -> Result<{ret}, {}>", self.error_type())
        } else if nothing {
            String::new()
        } else {
            format!(" -> {ret}")
        };
        let mut params = params;
        if let Some(level) = self.d.fn_world.get(&self.f.root(t.node)) {
            params.push(if *level == 2 { "&mut World" } else { "&World" }.to_string());
        }
        format!("dyn Fn({}){ret}", params.join(", "))
    }

    /// The type of a loan of the value, as parameters have.
    pub fn param_ty(&mut self, t: Ty, exclusive: bool) -> String {
        self.param_ty_as(t, self.f.null(t), exclusive)
    }

    pub fn param_ty_as(&mut self, t: Ty, null: bool, exclusive: bool) -> String {
        if self.is_copy(t) {
            return self.ty(t);
        }
        let exclusive_ = if exclusive { "mut " } else { "" };
        let inner = match self.f.shape(t) {
            Shape::Str => "&str".to_string(),
            Shape::Lib(name) => {
                let kind = crate::kinds::kind(name);
                format!("&{exclusive_}{}", kind.map_or("()", |k| if exclusive { k.owned } else { k.lent }))
            }
            Shape::Builder if !exclusive => "&str".to_string(),
            Shape::Fn if self.changing(t) => {
                format!("&mut {}", self.function_ty(t).replacen("dyn Fn(", "dyn FnMut(", 1))
            }
            Shape::Fn => format!("&{}", self.function_ty(t)),
            // An array keeps its length.
            shape
                if *shape == Shape::Array && !(exclusive && self.f.grows(t))
                    || *shape == Shape::List && !exclusive =>
            {
                let a = self.f.arg(t, 0);
                format!("&{exclusive_}[{}]", self.ty(a))
            }
            Shape::Class(c) if !self.is_exception(c) && self.is_shared(c) => {
                format!("&{}", self.type_name(c))
            }
            _ => format!("&{exclusive_}{}", self.ty_there(t)),
        };
        if null { format!("Option<{inner}>") } else { inner }
    }

    pub fn repr_of_field(&self, class: &str, name: &str) -> (Ty, bool) {
        let t = self.f.fields[&(class.to_string(), name.to_string())];
        let null = self.f.null(t) || self.plan.optional.contains(&(class.to_string(), name.to_string()));
        (t, null)
    }

    // ---- demand

    pub fn want(&mut self, w: Wanted) {
        if self.seen.insert(w.clone()) {
            self.work.push(w);
        }
    }

    /// The name of a function, unique in the type (or the module) that it is written in.
    pub fn function_name(&mut self, scope: &str, key: &str, base: &str, more: &str) -> String {
        let names = self.taken.entry(scope.to_string()).or_default();
        if let Some(name) = names.of.get(key) {
            return name.clone();
        }
        let mut name = base.to_string();
        if names.taken.contains(&name) {
            name = format!("{}_{more}", base.trim_end_matches('_'));
        }
        let mut n = 2;
        while names.taken.contains(&name) {
            name = format!("{base}_{n}");
            n += 1;
        }
        names.taken.insert(name.clone());
        names.of.insert(key.to_string(), name.clone());
        name
    }

    /// Of the statics that classes have under one name, the one that the program names most gets it.
    fn name_statics(&mut self) {
        let p = self.p;
        let mut own: HashMap<&str, usize> = HashMap::new();
        p.statics.iter().for_each(|s| *own.entry(&s.name).or_default() += 1);
        let mut times: BTreeMap<(&str, &str), usize> = BTreeMap::new();
        for m in p.methods.values() {
            walk(
                m.body.as_deref().unwrap_or_default(),
                &mut |e| {
                    if let ExprKind::Static { class, name } = &e.kind
                        && own.get(&**name).is_some_and(|n| *n > 1)
                    {
                        *times.entry((class, name)).or_default() += 1;
                    }
                },
                &mut |_| {},
            );
        }
        let mut most: Vec<((&str, &str), usize)> = times.into_iter().collect();
        most.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
        most.into_iter().for_each(|((class, name), _)| _ = self.static_name(class, name));
    }

    pub fn finish(mut self) -> Result<Written, Refusal> {
        let entry = self.p.entry.clone();
        self.name_pools();
        let free = self.taken.entry(String::new()).or_default();
        free.taken.insert("main".into());
        free.of.insert(format!("{}.{}", entry.0, entry.1), "main".into());
        self.name_statics();
        self.want(Wanted::Method(entry));
        crate::passed_step("    planned");
        let main;
        // Putting the program together can still ask for more, such as the text of an error.
        loop {
            while let Some(w) = self.work.pop() {
                self.write(w);
            }
            crate::passed_step("    functions");
            let text = self.assemble();
            if self.work.is_empty() {
                let before = self.written.clone();
                self.name_objects();
                let text = if self.written == before { text } else { self.assemble() };
                main = unchanged::asked_directly(&text, &self.late);
                break;
            }
        }
        self.gate();
        self.d.known().wanted = self.seen.iter().cloned().collect();
        self.d.known().statics = std::mem::take(&mut self.statics_used);
        if !self.errors.is_empty() {
            return Err(Refusal::program(self.errors.into_iter().collect()));
        }
        let mut fields: HashMap<(String, String), Vec<(String, String)>> = HashMap::new();
        for (i, family) in self.plan.families.clone().iter().enumerate() {
            let Some(name) = self.names.get(&i).cloned() else { continue };
            for c in self.from_above(&family.classes) {
                for f in self.p.classes[&c].fields.clone().iter().filter(|f| !f.is_static) {
                    let rust = self.field_name(&c, &f.name);
                    let mut holders = vec![name.clone()];
                    if family.form == Form::Enum {
                        let within = family.members.iter().filter(|m| lineage(self.p, m).contains(&c));
                        holders = within.map(|m| self.variant(m)).collect();
                    }
                    for holder in holders {
                        fields.entry((holder, rust.clone())).or_default().push((c.clone(), f.name.clone()));
                    }
                }
            }
        }
        let pools = self.pools.iter().filter_map(|(ty, name)| {
            let id = self.ids.get(ty)?.clone();
            Some(ids::Pool { name: name.clone(), id, of: ty.clone() })
        });
        let pools = pools.collect();
        let methods = self.written.into_iter().map(|((.., k), text)| (k, text));
        let mut texts: Vec<(MethodKey, String)> =
            methods.filter(|(k, _)| self.p.methods.contains_key(k)).collect();
        let entry = main[main.find("\nfn main()").map_or(0, |i| i + 1)..].to_string();
        texts.push((self.p.entry.clone(), entry));
        let flat = |(i, f): (usize, &Family)| self.names.get(&i).filter(|_| f.form == Form::Flat).cloned();
        let kinds: Vec<String> = self.plan.families.iter().enumerate().filter_map(flat).collect();
        let apart = self.plan.families.iter().enumerate().filter(|(_, f)| f.storage == Storage::Owned);
        let single = apart.filter_map(|(i, f)| Some((self.names.get(&i)?.clone(), f.name.clone()))).collect();
        let mut written = Written {
            functions: self.functions,
            main,
            helpers: self.helpers,
            marks: self.marks,
            texts,
            fields,
            pools,
            single,
            borrowed: self.plan.borrowed.clone(),
        };
        written.one_for_all_kinds(&kinds);
        Ok(written)
    }
}

#[derive(Default)]
pub struct Written {
    /// What each method is called in Rust: `Shop::sell`.
    pub functions: BTreeMap<MethodKey, String>,
    pub main: String,
    pub helpers: BTreeSet<&'static str>,
    pub marks: Vec<Repair>,
    /// The functions of the program's methods, as they are in the text.
    pub texts: Vec<(MethodKey, String)>,
    /// The fields of the program, by the name of the type or variant and the field's own.
    pub fields: HashMap<(String, String), Vec<(String, String)>>,
    /// The lists of the objects that others know by an id.
    pub pools: Vec<ids::Pool>,
    /// The structs whose objects cannot be copied, by their names, and the families that they are of.
    pub single: HashMap<String, String>,
    /// The fields that hold a loan of what their objects are made with.
    pub borrowed: BTreeSet<(String, String)>,
}

pub fn group_of(p: &Closed, plan: &Plan, k: &MethodKey) -> MethodKey {
    let instance = p.methods.get(k).is_none_or(|m| m.kind == MethodKind::Instance);
    if instance && plan.family_of.contains_key(&k.0) {
        (format!("family {}", plan.family(&k.0).name), k.1.clone())
    } else {
        k.clone()
    }
}

pub fn prim(t: &Type) -> &'static str {
    match t {
        Type::Bool => "bool",
        Type::I8 => "i8",
        Type::U8 => "u8",
        Type::I16 => "i16",
        Type::I32 => "i32",
        Type::Size => "usize",
        Type::I64 => "i64",
        Type::Char => "char",
        Type::F32 => "f32",
        Type::F64 => "f64",
        Type::Index => "usize",
        _ => "()",
    }
}
