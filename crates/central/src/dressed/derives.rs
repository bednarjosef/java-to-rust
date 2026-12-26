//! Every type can be shown to who looks for a mistake, `#[derive(Debug)]`, if what is in it can.

use crate::generate::edits::{Edits, at};
use crate::generate::syntax::parsed;
use hashbrown::{HashMap, HashSet};
use syn::{Attribute, GenericArgument, Item, PathArguments, Type};

/// Types of the libraries that can be shown if what they are of can.
const SHOWN: [&str; 74] = [
    "Arc",
    "AtomicBool",
    "AtomicI32",
    "AtomicI64",
    "AtomicU32",
    "AtomicU64",
    "AtomicUsize",
    "BTreeMap",
    "BTreeSet",
    "BinaryHeap",
    "BufReader",
    "BufWriter",
    "Box",
    "Cell",
    "Chars",
    "Child",
    "Condvar",
    "Cow",
    "Duration",
    "File",
    "FxHashMap",
    "FxHashSet",
    "HashMap",
    "HashSet",
    "IndexMap",
    "IndexSet",
    "Instant",
    "IntoIter",
    "JoinHandle",
    "LazyCell",
    "LazyLock",
    "LinkedList",
    "Mutex",
    "MutexGuard",
    "OnceCell",
    "OnceLock",
    "Option",
    "Ordering",
    "Path",
    "PathBuf",
    "Peekable",
    "PhantomData",
    "Range",
    "RangeInclusive",
    "Rc",
    "Receiver",
    "RefCell",
    "Regex",
    "Result",
    "Reverse",
    "RwLock",
    "Sender",
    "SmallVec",
    "Stdin",
    "StdinLock",
    "Stdout",
    "String",
    "SystemTime",
    "ThreadId",
    "Value",
    "Vec",
    "VecDeque",
    "Weak",
    "Wrapping",
    "bool",
    "char",
    "f32",
    "f64",
    "i32",
    "i64",
    "str",
    "u32",
    "u64",
    "usize",
];

const SHORT: [&str; 6] = ["i8", "i16", "i128", "u8", "u16", "u128"];

/// What a derive is of, and what is in it.
struct Kind<'a> {
    /// Whether it is in the program itself, and not in its library.
    ours: bool,
    attrs: &'a [Attribute],
    /// Where it starts after what is said about it.
    start: usize,
    held: Vec<&'a Type>,
    /// The names of the types that it is made for.
    open: HashSet<String>,
}

/// The program and its library with `Debug` for all types that can have it.
pub fn shown(main: String, support: Option<String>) -> (String, Option<String>) {
    let Some(file) = parsed(&main) else { return (main, support) };
    let library = support.as_deref().and_then(parsed);
    let mut kinds: HashMap<String, Kind> = HashMap::new();
    let mut names = HashSet::new();
    let mut by_hand = HashSet::new();
    let items = file.items.iter().map(|i| (true, i));
    let more = library.iter().flat_map(|f| f.items.iter()).map(|i| (false, i));
    for (ours, item) in items.chain(more) {
        let (name, attrs, vis, start, generics, held): (_, _, _, _, _, Vec<&Type>) = match item {
            Item::Struct(s) => {
                let held = s.fields.iter().map(|f| &f.ty).collect();
                (&s.ident, &s.attrs, &s.vis, at(&s.struct_token), &s.generics, held)
            }
            Item::Enum(e) => {
                let held = e.variants.iter().flat_map(|v| v.fields.iter().map(|f| &f.ty)).collect();
                (&e.ident, &e.attrs, &e.vis, at(&e.enum_token), &e.generics, held)
            }
            Item::Type(t) => {
                names.insert(t.ident.to_string());
                continue;
            }
            Item::Impl(i) => {
                let of = i.trait_.as_ref().and_then(|(_, path, _)| path.segments.last());
                if of.is_some_and(|s| s.ident == "Debug")
                    && let Some(name) = crate::generate::syntax::type_name(&i.self_ty)
                {
                    by_hand.insert(name);
                }
                continue;
            }
            _ => continue,
        };
        let start = match vis {
            syn::Visibility::Inherited => start.start,
            vis => at(vis).start,
        };
        let open = generics.type_params().map(|t| t.ident.to_string()).collect();
        kinds.insert(name.to_string(), Kind { ours, attrs, start, held, open });
    }
    // The other names of types, which are for numbers and the like.
    let aliases: HashMap<String, &Type> = file
        .items
        .iter()
        .chain(library.iter().flat_map(|f| f.items.iter()))
        .filter_map(|i| match i {
            Item::Type(t) => Some((t.ident.to_string(), &*t.ty)),
            _ => None,
        })
        .collect();
    let mut fine: HashSet<&str> = kinds.keys().map(String::as_str).collect();
    // Each that cannot be shown can be in others.
    loop {
        let before = fine.len();
        let can: HashSet<&str> = fine
            .iter()
            .copied()
            .filter(|name| {
                let kind = &kinds[*name];
                let known = Known { fine: &fine, kinds: &kinds, aliases: &aliases, open: &kind.open };
                by_hand.contains(*name) || kind.held.iter().all(|t| known.can_be_shown(t))
            })
            .collect();
        fine = can;
        if fine.len() == before {
            break;
        }
    }
    let mut ours = Edits::new(&main);
    let theirs = support.clone().unwrap_or_default();
    let mut of_library = Edits::new(&theirs);
    for name in fine {
        if by_hand.contains(name) {
            continue;
        }
        let kind = &kinds[name];
        let edits = if kind.ours { &mut ours } else { &mut of_library };
        let derive = kind.attrs.iter().find(|a| a.path().is_ident("derive"));
        let Some(syn::Meta::List(list)) = derive.map(|a| &a.meta) else {
            edits.put(kind.start..kind.start, "#[derive(Debug)]\n");
            continue;
        };
        let all = list.tokens.to_string().replace(' ', "");
        let others: Vec<&str> = all.split(',').filter(|d| !d.is_empty() && *d != "Debug").collect();
        let all: Vec<&str> = std::iter::once("Debug").chain(others).collect();
        edits.put(at(&list.tokens), all.join(", "));
    }
    let whole = |edits: &Edits, text: &str| edits.rendered(&(0..text.len()));
    let new = whole(&ours, &main);
    let library = support.as_ref().map(|text| whole(&of_library, text));
    (new, library)
}

struct Known<'a> {
    fine: &'a HashSet<&'a str>,
    kinds: &'a HashMap<String, Kind<'a>>,
    aliases: &'a HashMap<String, &'a Type>,
    open: &'a HashSet<String>,
}

impl Known<'_> {
    fn can_be_shown(&self, ty: &Type) -> bool {
        match ty {
            Type::Array(a) => self.can_be_shown(&a.elem),
            Type::BareFn(_) => true,
            Type::Paren(p) => self.can_be_shown(&p.elem),
            Type::Reference(r) => self.can_be_shown(&r.elem),
            Type::Slice(s) => self.can_be_shown(&s.elem),
            Type::Tuple(t) => t.elems.len() <= 12 && t.elems.iter().all(|t| self.can_be_shown(t)),
            Type::Path(p) if p.qself.is_none() => {
                let Some(last) = p.path.segments.last() else { return false };
                let name = last.ident.to_string();
                let known = if let Some(of) = self.aliases.get(&name) {
                    self.can_be_shown(of)
                } else if self.kinds.contains_key(&name) {
                    self.fine.contains(name.as_str())
                } else {
                    self.open.contains(&name)
                        || SHOWN.contains(&name.as_str())
                        || SHORT.contains(&name.as_str())
                };
                known
                    && match &last.arguments {
                        PathArguments::None => true,
                        PathArguments::AngleBracketed(all) => all.args.iter().all(|a| match a {
                            GenericArgument::Type(t) => self.can_be_shown(t),
                            GenericArgument::Lifetime(_) | GenericArgument::Const(_) => true,
                            _ => false,
                        }),
                        PathArguments::Parenthesized(_) => false,
                    }
            }
            _ => false,
        }
    }
}
