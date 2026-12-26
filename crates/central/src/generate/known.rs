//! What the generator asks of the whole program again and again, worked out once.

use super::{Gen, arguments, camel};
use crate::ir::{ExprKind, walk};
use crate::specialize::MethodKey;
use crate::spread::{Set, Thing, spread};
use crate::touches;
use hashbrown::{HashMap, HashSet};
use std::sync::OnceLock;

#[derive(Default)]
pub struct Known {
    ops: OnceLock<HashSet<String>>,
    alone: OnceLock<HashSet<MethodKey>>,
    overloads: OnceLock<HashMap<(String, String), Vec<MethodKey>>>,
    makes: OnceLock<HashMap<MethodKey, Set<Thing>>>,
    pub keys: OnceLock<super::by_equals::Keys>,
}

fn short(method: &str) -> &str {
    method.split_once('/').map_or(method, |(name, _)| name)
}

/// Where a word begins inside of a name.
fn words(name: &str) -> impl DoubleEndedIterator<Item = usize> {
    name.char_indices().filter(|(i, c)| *i > 0 && c.is_ascii_uppercase()).map(|(i, _)| i)
}

/// Whether these can be the names of the variants of one enum.
fn apart(names: &[String]) -> bool {
    let first = |s: &String| s.starts_with(|c: char| c.is_ascii_uppercase()) && s != "Self";
    names.iter().all(first) && names.iter().collect::<HashSet<_>>().len() == names.len()
}

impl Gen<'_> {
    /// The name of a class among those of its family, without the word that they all end or begin
    /// with: `Node::Add`, not `Node::AddNode`.
    pub fn variant(&self, class: &str) -> String {
        let i = self.family_index(class);
        let known = self.variants_known.borrow().get(&i).map(|names| names[class].clone());
        known.unwrap_or_else(|| {
            let names = self.variants(i);
            let mine = names[class].clone();
            self.variants_known.borrow_mut().insert(i, names);
            mine
        })
    }

    fn variants(&self, i: usize) -> HashMap<String, String> {
        let family = &self.plan.families[i];
        let mut all: Vec<&String> =
            family.members.iter().chain(&family.classes).chain([&family.name]).collect();
        let mut seen = HashSet::new();
        all.retain(|c| seen.insert(*c));
        let short = |c: &String| camel(&self.p.classes[c].short);
        let mut names: Vec<String> = all.iter().map(|c| short(c)).collect();
        let many = |names: &[String], n: &String| names.iter().filter(|m| *m == n).count() > 1;
        // The class around it tells two of the same name apart.
        let outer = |c: &str| {
            let path = c.split('<').next().unwrap_or(c);
            path.rsplit('.').nth(1).filter(|o| o.starts_with(char::is_uppercase)).map(camel)
        };
        // Kinds of one class are told apart by what they are for.
        let before = names.clone();
        let source = |c: &str| self.p.kinds.get(c).map(|k| &k.0);
        for (i, (c, n)) in all.iter().zip(&mut names).enumerate().take(family.members.len()) {
            let mut others =
                all.iter().enumerate().filter(|(j, o)| *j != i && before[*j] == *n && !o.is_empty());
            let of = arguments(c);
            if !of.is_empty()
                && many(&before, n)
                && others.all(|(_, o)| source(o).is_some() && source(o) == source(c))
                && !before.contains(&of)
            {
                *n = of;
            }
        }
        let before = names.clone();
        for (c, n) in all.iter().zip(&mut names) {
            if many(&before, n) {
                n.insert_str(0, &outer(c).unwrap_or_default());
            }
        }
        for i in 0..names.len() {
            let mut n = 2;
            while names[..i].contains(&names[i]) {
                names[i] = format!("{}{n}", names[i].trim_end_matches(char::is_numeric));
                n += 1;
            }
        }
        let members = family.members.len();
        if members > 1 {
            let mine = &mut names[..members];
            let last = words(&mine[0]).next_back().map(|at| mine[0][at..].to_string());
            let first = words(&mine[0]).next().map(|at| mine[0][..at].to_string());
            let without = |cut: &dyn Fn(&String) -> Option<String>| {
                let short: Option<Vec<String>> = mine.iter().map(cut).collect();
                short.filter(|s| apart(s))
            };
            let short = last
                .and_then(|w| without(&|n| n.strip_suffix(&*w).map(str::to_string)))
                .or_else(|| first.and_then(|w| without(&|n| n.strip_prefix(&*w).map(str::to_string))))
                .or_else(|| {
                    // `Statement::Let` for a `LetStatement` among others.
                    let of = self.names.get(&i)?;
                    let cut =
                        |n: &String| n.strip_suffix(&**of).filter(|n| !n.is_empty()).unwrap_or(n).to_string();
                    without(&|n| Some(cut(n)))
                });
            if let Some(short) = short {
                mine.clone_from_slice(&short);
            }
        }
        all.into_iter().cloned().zip(names).collect()
    }

    /// Whether the program has the operation somewhere.
    pub fn asks(&self, op: &str) -> bool {
        let ops = self.known.ops.get_or_init(|| {
            let mut ops = HashSet::new();
            for m in self.p.methods.values() {
                walk(
                    m.body.as_deref().unwrap_or_default(),
                    &mut |e| {
                        if let ExprKind::Op(n, _) = &e.kind
                            && !ops.contains(n)
                        {
                            ops.insert(n.clone());
                        }
                    },
                    &mut |_| {},
                );
            }
            ops
        });
        ops.contains(op)
    }

    /// Whether some call runs exactly this method, so that it needs a function of its own.
    pub fn called_alone(&self, key: &MethodKey) -> bool {
        let alone = self.known.alone.get_or_init(|| {
            let mut alone = HashSet::new();
            let mut see = |e: &crate::ir::Expr| {
                let ExprKind::Call { class, method, direct, .. } = &e.kind else { return };
                let of = |class: &str| (class.to_string(), method.clone());
                if *direct {
                    alone.insert(of(class));
                } else if !self.plan.for_all(class, method) {
                    let targets = self.p.targets(class, method);
                    if let Some((_, first)) = targets.first()
                        && targets.iter().all(|(_, o)| o == first)
                    {
                        alone.insert(of(first));
                    }
                }
            };
            for m in self.p.methods.values() {
                walk(m.body.as_deref().unwrap_or_default(), &mut see, &mut |_| {});
            }
            alone
        });
        alone.contains(key)
    }

    /// The methods of the class that are called the same as this one, which is one of them.
    pub fn overloads(&self, key: &MethodKey) -> &[MethodKey] {
        let all = self.known.overloads.get_or_init(|| {
            let mut all: HashMap<(String, String), Vec<MethodKey>> = HashMap::new();
            for k in self.p.methods.keys() {
                all.entry((k.0.clone(), short(&k.1).to_string())).or_default().push(k.clone());
            }
            all
        });
        all.get(&(key.0.clone(), short(&key.1).to_string())).map_or(&[], Vec::as_slice)
    }

    /// What the method makes, with all that it calls.
    pub fn makes(&self, key: &MethodKey) -> Option<&Set<Thing>> {
        let all = self.known.makes.get_or_init(|| {
            let (mut makes, mut calls) = (HashMap::new(), HashMap::new());
            for (k, m) in &self.p.methods {
                let body = m.body.as_deref().unwrap_or_default();
                makes.insert(k.clone(), self.made_in(body));
                calls.insert(k.clone(), touches::direct_calls(self.p, body));
            }
            makes.insert(touches::unsaid(), Set::default());
            calls.insert(touches::unsaid(), self.p.unsaid().cloned().collect());
            spread(&mut makes, &calls, Set::join);
            makes
        });
        all.get(key)
    }
}
