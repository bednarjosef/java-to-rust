# The central layer

`crates/central` turns programs into Rust that reads as if it had been written in Rust. It does not
know the language that a program comes from: a *front end* reads the source and writes the program
as **Core**, and everything after that works on Core alone. A new language needs a front end and
nothing else. There are two: [`frontends/java`](../frontends/java), on javac's trees, and
[`frontends/python`](../frontends/python), on Python's own `ast`.

```
Program.java ── frontends/java ───┐
                                  ├─► Core (JSON) ─► crates/central ─► main.rs, support.rs
program.py ──── frontends/python ─┘
```

It is a porter, not the exact translation that `crates/translator` makes: the Rust does what the
program does, in the way that a Rust program would. Where a language leaves something open, or where
only the look of the output is concerned, Rust's way is taken: the order of hash maps and sets, how a
floating-point number is printed, its last digit. Texts count characters. Classes, methods and
comments of the original are not carried over as such: what the program needs decides which types and
functions there are.

```bash
cargo build --release -p central
target/release/central Program.java                    # prints main.rs
target/release/central src/ --main com.example.Main --crate out/   # writes a Cargo project
target/release/central Program.java --run              # builds it and runs it
```

`--survey` counts what stands in the way of a large program without translating it, `--explain` says
how the result came about, and `--help` lists the rest. Where something is an `Option` in the Rust and
should not be, `CENTRAL_WHY=why.txt` in the environment writes down for each such value which places hand
it on, back to the one where nothing is there. `CENTRAL_SIZES=sizes.txt` does the same for whole numbers: which
are a `usize`, how large each can be, and what it gets that can be negative.

For work on the steps that make the Rust read well, `CENTRAL_STEP=one_name target/debug/central main.rs`
prints what one of them makes of a Rust program, without rustc's word on it (the names are in `step` of
[`lib.rs`](../crates/central/src/lib.rs)).

## What a front end gives

One JSON object, the `Program` of [`ir.rs`](../crates/central/src/ir.rs), which is the whole
interface; its types are the reference. Python's:

| Field | What it says | Python |
|---|---|---|
| `language` | a name, for messages | `"python"` |
| `overflow` | what `+` does past the end of a number's range | `"Trap"`: `int` is `I64`, and the program stops where 64 bits do not do |
| `manner.texts` | how missing values and containers look as text | `"Literal"`: `["a", 1]`; Java's is `"Bare"`: `[a, 1]` |
| `entry` | the class and the method to start with | the module's own statements, as `main/0` |
| `command` | the arguments that the program lets its library read from the command line | what `argparse` is told |
| `failures` | the program's exception for each failure of an operation | `"Index": "IndexError"`, `"Key": "KeyError"` |
| `messages` | what those say; `{}` is the value they are about, `{text}` its text | `"Index": "list index out of range"` |
| `names` | what the program calls plain types | `"I64": "int"` |
| `containers` | interfaces that containers have as well as classes, and the operations that their methods are then; a function that takes one names the function for a container | none; Java's `Iterable` |
| `hex` | the whole numbers that the source writes in base 16, and nowhere in base 10 | `0xFFFF` |
| `classes` | the classes, with fields and methods | one for the module, one for each `class` |

**Everything has a type.** Each expression carries its type (`t`) and line (`l`). Numbers have a
size, a value that can be missing is `Boxed` if it is a number, and containers say what they hold.
Python's front end infers what the annotations leave out ([`shapes.py`](../frontends/python/shapes.py));
`Any` is for a place whose type follows from what flows into it.

**Code is plain.** Statements are `Let`, `If`, `Loop`, `Each`, `Return`, `Throw`, `Try` and a few
more; expressions are literals, locals, fields, calls, arithmetic, closures and *operations*. What
exists in one language only, the front end takes apart: a comprehension is a stream with
`stream.map` and `stream.filter`, the functions of a module are the static methods of a class.

**The library is a set of operations.** `["Op", [name, arguments]]` names what every language's
library has: `list.push`, `map.get`, `str.split`, `stream.sorted`, `math.max`, `out.println`. The
front end maps its library onto them ([`calls.py`](../frontends/python/calls.py)), and the central
layer writes each as Rust would: `str.words` is `split_whitespace()`, `stream.any` is `.any(..)`.
Those whose names do not say enough are explained at `Op` in `ir.rs`.
A class of the library that is more than a few operations can be written in the language itself: Java's
`StringTokenizer`, `Writer` and `ByteArrayInputStream` are classes of our own in
[`frontends/java/library`](../frontends/java/library), which are ported with the program that names them.
Single methods that few programs call are there as well: `IntegerMethods.java` has `Integer.decode` and
its like as static methods, and a call of the library's becomes a call of ours. Where a program reads
character by character, its `BufferedReader` is ours, but one that a method makes itself and asks only for
lines is the lines of the text.
Python's `random` and `statistics` are such modules, in
[`frontends/python/library`](../frontends/python/library): `random` gives the numbers that Python gives for
the same seed.
So is an iterator that is kept or handed on where the program has iterators of its own besides the
library's: a library's iterator is a place in what it goes through, which only a loop can say.
Where languages differ in meaning, the names do too, and the front end takes the one it means:

| | from the start | from either end, or rounding down |
|---|---|---|
| element, part | `list.get`, `list.set`, `str.char_at`, `str.sub` | `list.at`, `list.put`, `str.at`, `list.slice`, `str.slice` |
| division | `Binary` with `Div`, `Rem` | `math.floor_div`, `math.floor_mod` |

**What objects are asked for has fixed names.** The methods `toString/0`, `equals/1`, `hashCode/0`
and `compareTo/1` are what texts, comparisons and collections ask of an object, and `literal/0` is
its text in a container. Python's `__str__`, `__eq__`, `__hash__` and `__repr__` get these names, and
so do the methods that `@dataclass` makes. `equals/1` takes an object of its own class, and says
with `Is` or `class_of` where another one is not equal. `Record` is the kind of a class that is compared by its
fields.

**What it cannot say, it refuses**, with the construct and its line. A front end never guesses.

## What it need not think about

Ownership, borrowing, lifetimes, `Option`, `Result`, `usize`, enums for class hierarchies, where a
shared object lives, whether a loop becomes an iterator, which names a tuple's parts get, the names of
types and functions in Rust. All of that is found from Core, and rustc checks the result before it is
given out.

## From Core to Rust

**The program is seen as a whole and made concrete** ([`specialize.rs`](../crates/central/src/specialize.rs)).
From the entry on, only what can run is kept, with a copy of each generic class for the types it is
used with. A method that takes something to go over, whatever kind it is, is made for each kind that it gets,
and where a list of one class goes to a place for one of its superclass, both hold the superclass
([`narrower.rs`](../crates/central/src/narrower.rs)). What stands behind a condition that only constants
decide, such as `if DEBUG`, never does or always does ([`flags.rs`](../crates/central/src/flags.rs)), and
code that needs something which is never there ends where it asks for it
([`always.rs`](../crates/central/src/always.rs)). A handler for what nothing in the program raises, such
as an `ArrayStoreException`, goes ([`failures.rs`](../crates/central/src/failures.rs)).

**What it does not need is dissolved** ([`dissolve.rs`](../crates/central/src/dissolve.rs),
[`simplify.rs`](../crates/central/src/simplify.rs)), round after round until nothing changes: functions
that only read a field or hand their arguments on, parameters that always get the same value, fields
that nothing reads, lists that things are only put into, wherever they are handed on to
([`unheard.rs`](../crates/central/src/unheard.rs)), classes that hold one thing, and what is only done for objects that the program
has none of ([`nobody.rs`](../crates/central/src/nobody.rs)): events without a listener. An object of an
inner class that has nothing but the object around it is that object
([`wrappers.rs`](../crates/central/src/wrappers.rs)): a hook has the tower that threw it for a host, and
what it asks the host are methods of the tower. Loops and tests take the shape that Rust has a word
for: a hand-walked iterator is a `for`, a list that is only filled is a `map(..).collect()`, `-1` for
"none" is an `Option`. An array with a count of what is in use is a `Vec`, and so is each of the arrays in
an array that have such counts in a second one ([`grown.rs`](../crates/central/src/grown.rs)):
`next[a].push(b)` for `next[a][degree[a]++] = b`. An `Option` is also what is left of an empty list that stands for none, which a program tells from other empty
ones by asking whether it is that very list ([`sentinels.rs`](../crates/central/src/sentinels.rs)); where it
cannot be followed everywhere, asking becomes a `todo!`. One that nobody asks about is a new list in
each place. Numbers that are only ever 0 or 1, and that the program takes for no and yes, are `bool`s
together with all that gets its value from them ([`truths.rs`](../crates/central/src/truths.rs)): what
was C once says `(blocked(x, y) & 1) != 0`. A variable that gets another value for good is another variable
([`again.rs`](../crates/central/src/again.rs)): `let text = text.trim();`. What a call does on the way
to one of the positions of a copy between arrays comes before the copy
([`placed.rs`](../crates/central/src/ahead/placed.rs)). An object whose part
gets a new value is found before that value is worked out, and only once, if the order can be told
([`found.rs`](../crates/central/src/found.rs)): `let entry = stack.pop(); entry.total += next();`. A name that a test gives in the
middle of a condition is given before it, or in a condition of its own after what is asked first
([`subjects.rs`](../crates/central/src/subjects.rs)). A constructor that copies the
list it is given takes it instead, and only a caller that goes on with its list copies it
([`given.rs`](../crates/central/src/given.rs)). A constructor does what it does with the object as a
whole, such as to hand it on, only once the object has all of its fields, if nothing can tell
([`made.rs`](../crates/central/src/made.rs)): in Java they are missing until then. Where one of its parts
keeps the object, it is given the place that the object is about to get: `let this = self.cranes.len();`.
What an object is given right after it was made, by one call after the other, it has from the outset
([`outset.rs`](../crates/central/src/outset.rs)): `View::new(name, side)`.
A chain of calls that each give the object back is a step at a time
([`built.rs`](../crates/central/src/built.rs)), `builder.stop("Mill"); builder.fare(3);`, and what a
builder, or any other object, hands on when nobody uses it any more, a list or an object of the
program, goes over to the next holder ([`spent.rs`](../crates/central/src/spent.rs)):
`fn build(self) -> Machine { Machine { engine: self.engine, stops: self.stops } }`.
An object that another one keeps only to ask it for one field that never changes is not kept, but what
the field holds is ([`instead.rs`](../crates/central/src/instead.rs)): the run of a task, an object of
an inner class in Java, has the task's `plan`, not the task.
Whoever gets one with a call that gives it back, `builder.any_of("*_").build()`, has the same object.
What an object works out when it is asked for the first time and then remembers, its text or its hash
code, it works out each time ([`remembered.rs`](../crates/central/src/remembered.rs)), and an exception
whose `getMessage` puts its message together has it from its constructor
([`worded.rs`](../crates/central/src/worded.rs)).
A visitor is a `match` on what it visits
([`opened.rs`](../crates/central/src/opened.rs)), and a chain of builder calls is the struct that it
builds, written out, `Self { radius, ..base }` where the builder starts with another object
([`built.rs`](../crates/central/src/built.rs)). A builder that gets its values over several statements,
and then only hands on what it has, is the object from the start
([`builders.rs`](../crates/central/src/builders.rs)): `card.cost = 3;`. An object that looks through a text for a pattern, match
after match, is what the crate `regex` finds: `if let Some(m) = DATE.captures(text)`,
`for m in WORD.find_iter(text)` ([`matchers.rs`](../crates/central/src/matchers.rs)). Its `$` is only the
very end of a text, also where the last line has an end of its own, and its `.` everything but `\n`.
Where a pattern of the program looks at what stands around a place, or goes back to what a part of it
matched, all of them are of the crate `fancy-regex`. Digests of bytes, `Sha256::digest(data)`, come from the
crates `sha2`, `sha1` and `md-5` ([`digests.rs`](../crates/central/src/digests.rs)).

A sorted map or set with an order of its own holds its keys in a record that has this order
([`ordered.rs`](../crates/central/src/ordered.rs)): `BTreeMap<ByLength, usize>` with an `Ord` for
`ByLength`. An array that the program looks at as a list, `Arrays.asList(names)`, is that list
([`listed.rs`](../crates/central/src/listed.rs)).

**What is written out is known before the program runs**
([`constants.rs`](../crates/central/src/constants.rs)). A number, a text or a table that never changes is a
`const`, also where it names others, and a `match` names it, too: `PLUS => left + right`. So is a set that is only asked what it has: `KEYWORDS.contains(&word)`,
and a function that gets nothing but such sets takes `&[&str]`. A map that is only looked into is a
function: `match name { "small" => Some(1), .. }`. Lists of such values are lent, as `&'static [&str]`,
and never made anew. Records of such values count, too: `const ALL: [Entry; 4]`, also where their
constructor checks what it is given, if it finds nothing wrong. What a block of code puts into a table before anything
asks for it counts as written out. A number or a text that the program works out at the start, from
nothing but itself, is worked out by the porter
([`evaluated.rs`](../crates/central/src/constants/evaluated.rs)): `const KING_TOWER: i32 = 31;`, and so is
what the constructor of an `enum` finds for each of its constants. Constants of several classes that have
one name and one value are one ([`once.rs`](../crates/central/src/constants/once.rs)). What
is made at the start and never changes after that is a `static`, in a `LazyLock` where code has to
make it ([`unchanged.rs`](../crates/central/src/unchanged.rs)); only what changes belongs to what the
program shares.

**Facts are found, not annotated**: which values can be missing ([`infer.rs`](../crates/central/src/infer.rs),
[`there.rs`](../crates/central/src/there.rs)), which numbers are positions and so `usize`
([`positions.rs`](../crates/central/src/positions.rs)), which failures something can tell and so are a
`Result` ([`failures.rs`](../crates/central/src/failures.rs)), and which arrays can live without the
heap ([`layout.rs`](../crates/central/src/layout.rs)): `[i32; 2]` for a pair that nothing writes to.
Java's bytes have a sign, which most programs take off right away, `b & 0xff`. Bytes that nothing asks for
their sign are `u8`, together with all arrays and variables that they come from or go to
([`octets.rs`](../crates/central/src/octets.rs)).
Java counts the letters of a text and Rust its bytes. In a text with letters beyond ASCII, what a search finds
is a place in bytes nonetheless, if the method only cuts the text there or compares such places
([`byte_places.rs`](../crates/central/src/byte_places.rs)): `&text[last..found.start()]`. Its first and
its last letter are found without counting ([`lasts.rs`](../crates/central/src/lasts.rs)):
`text.ends_with('.')`.
An array that a method only looks at says nothing about the others that go there: a constant and a
buffer can both be lent to it ([`lent.rs`](../crates/central/src/lent.rs)).

A number is a `usize` only where nothing negative can get into it, by the tests on the way there, and among
those that can be one, the ones are for which the fewest conversions are left: lengths, counts, what is less than
such a bound, elements of lists, keys and values of maps. One that is a position but can be the one before the
first counts up to there instead, if that leaves fewer conversions
([`until.rs`](../crates/central/src/until.rs)): `let mut j = i; while j > 0 && a[j - 1] > x`, `high` is one past
the last, and `top` how much is on a stack. Where nobody can tell -1 from 0, as in `while left < right`, the
difference ends at zero ([`floors.rs`](../crates/central/src/floors.rs)): `a.len().saturating_sub(1)`. A number
that a test has turned into a position is converted there, once
([`once.rs`](../crates/central/src/once.rs)): `if r < 0 || c < 0 { continue; }`, then
`let (r, c) = (r as usize, c as usize);`. A local that is only ever read as a wider number is one from the start
([`wider.rs`](../crates/central/src/wider.rs)), and a shift without a sign, `x >>> 16`, is `x >> 16` where nobody
sees the sign ([`low_bits.rs`](../crates/central/src/low_bits.rs)).

A method that would fail without what it is given, sooner or later and with nothing done that anyone can
tell, takes a value that is there, and so does one that looks something up by it that it cannot do
without. What was read through is there from then on, until it gets something else. So is what a method fills
whenever it runs, for whoever has called it, and what each constructor fills and nothing changes later, once
the object is made ([`start.rs`](../crates/central/src/there/start.rs)): `buffers.prepare(n)`, then
`buffers.cells`. What was looked up
to be kept in a list has to be found, unless the program ever asks whether
something in the list is missing: `found.push(self.units[&id])`. A text that an object is given only
later is empty until then, if nothing asks ([`later.rs`](../crates/central/src/later.rs)), and a field that
the first method running on a new object always fills, such as the `kind` of a reader that goes to its
first token, begins as any other constant ([`filled.rs`](../crates/central/src/filled.rs)).
The value that a round of a loop leaves for the next one in a variable has a name of its own until then
([`latest.rs`](../crates/central/src/latest.rs)): `let row = read(line, last); .. last = Some(row);`.
Tests for what is always there, or never, go ([`asked.rs`](../crates/central/src/asked.rs)), and a part
of an object that is asked for again and again gets a name
([`parts.rs`](../crates/central/src/parts.rs)): `let zone = entity.zone.unwrap();`.

**A failure that something catches is a `Result`**, from the place that raises it to the one that catches
it, and `?` in between. One that nothing catches ends the program where it happens, with the program's own
words: `assert!(charge > 0, "{name} is empty")`. A method that calls three or more others that can fail
where nothing catches it, such as one that reads the fields of a row, gives the failure to its callers
instead, if there are fewer of them than of those places. What a `finally` prints is
printed whatever goes wrong, a value that is missing included.

**Objects get the leanest home that holds** ([`plan.rs`](../crates/central/src/plan.rs)). A class with
subclasses is an `enum`, and what all kinds of a thing have stands beside the kind
([`common.rs`](../crates/central/src/common.rs)): `Step { row, kind }`. Kinds that the program mostly works
with one at a time are structs that the enum holds, `enum Order { Mill(Mill), Bake(Bake) }`, and each has
those fields itself if they stay as they are ([`among.rs`](../crates/central/src/among.rs)); kinds whose
objects are told apart by which one they are stay in the enum. An object with one owner is a plain value in it. One that is found in a list
or a map is named by its position ([`elements.rs`](../crates/central/src/elements.rs)) or its key
([`keyed.rs`](../crates/central/src/keyed.rs)). Objects that several places hold and that never change
are behind an `Rc`; that the method that makes one fills it in first, itself or with the methods of the
object, before anyone else has it, is no
change ([`young.rs`](../crates/central/src/young.rs)): `let row = Rc::new(row);`. What an object is
given to look at, it borrows if it is itself never kept
([`borrowed.rs`](../crates/central/src/borrowed.rs)), such as a tokenizer its text, a cursor its list or
a printer its tree: `struct Words<'a> { line: &'a str, at: usize }`. A method can give such an object, and
its head says what is lent where Rust does not know it: `fn longer<'a>(a: &'a Row, b: &'a Row) -> Steps<'a>`.
That is so if the class is only ever in locals, parameters, results and fields of other such objects, keeps what its constructor is given as it is,
and somebody goes on using that; what is new or handed over for good, it owns. Only those that several places hold and change go to a list of their own, and are
known by an index into it; where they are of several kinds, what each kind has is a struct of its own, and
none of that is beside the kind.
One that is given to another object and then used again is found there instead
([`handed.rs`](../crates/central/src/handed.rs)): `chain.queries` for `queries`, and a method that is
given both takes the chain alone ([`passed.rs`](../crates/central/src/passed.rs)). One that all of its
callers give four or more parts of one object takes the object
([`entire.rs`](../crates/central/src/entire.rs)): `cost(grid, x, y)`. If half of the calls or more hand
over the same constants, there is a shorter method for them
([`usually.rs`](../crates/central/src/usually.rs)), `self.plan(task, by)`, beside
`self.plan_with_delay(task, delay, false, by, None)`. What an object
would know twice, such as the action that an inner class is made in and that its superclass keeps
too, it knows once ([`twice.rs`](../crates/central/src/twice.rs)). A part that keeps its owner only to
ask it for what never changes keeps that instead ([`keepers.rs`](../crates/central/src/keepers.rs)):
`Unit { id, weapon: Weapon { unit_id: id } }`. The object that one of an inner class is made in is called
what it is ([`around.rs`](../crates/central/src/around.rs)): the `oven` of a timer.
What belongs to an object that is at hand wherever it is used does not keep it
([`belongs.rs`](../crates/central/src/belongs.rs)): the states of a parser, the nodes of a tree or what
walks a list are given their owner, `state.produce(parser)` and `walk.next(&ring)`, if the values of each
method can be followed back to one owner.
A record that is made anew with most of what the old one had is changed instead
([`renewed.rs`](../crates/central/src/renewed.rs)), if the field that gets it is the only holder of the old
one: `unit = new Unit(unit.name(), unit.route(), speed)` is `self.unit.speed = speed`, and the route has
one owner.
A part that is made for one object and stays with it is known by that object
([`paired.rs`](../crates/central/src/paired.rs)), if others keep it too or are handed both: where a grid
lists the views of its units and an aim is at a view, they have the units, `units[at].view.x`, and each
unit owns its view.
A queue whose order looks at something beside its elements, as the nodes of a graph go by `dist[node]`, has
that in each of them ([`carried.rs`](../crates/central/src/carried.rs)):
`open.push(Reverse((dist[node], node)))`. A text that an object
keeps to go through it letter by letter is a list of its letters
([`lettered.rs`](../crates/central/src/lettered.rs)), if it can have others than those of ASCII.

**An object that the program makes only once is not kept anywhere** ([`only.rs`](../crates/central/src/only.rs)),
if it would have to go to such a list, or if the program is large; nor is what holds it, if there is
only one of that. The world, the registry and the
scorer of a game, which all know each other, become one struct with the fields of all of them: what
they did are its methods, and nobody holds or hands on any of them. If that struct would have more than
16 fields, each object that had more than two of them stays a part of it, with the methods that have to
do with nothing else ([`parted.rs`](../crates/central/src/generate/parted.rs)): `self.clock.minute` and
`self.clock.text()`. The same goes for a list or a map
of theirs that every holder can only have got from the one field: it is read there. A place that asks
whether one of them is there yet keeps the answer, `loaded: bool`, if nothing else is left of the object
([`tokens.rs`](../crates/central/src/tokens.rs)). What is made when it is asked for first is tested for
once, however often the original did so for its threads
([`cached.rs`](../crates/central/src/cached.rs)). The struct is called after the object that `main` works with,
or else after the one that the most places held, and is made by its `new` ([`maker.rs`](../crates/central/src/generate/maker.rs)).

**rustc settles the rest** ([`oracle.rs`](../crates/central/src/oracle.rs)). The first draft borrows
everywhere and copies nothing. Marks in it tie each complaint of the borrow checker to the decisions
near it, and the cheapest of them moves on: lend for a shorter time, copy, take, name by index, move
the class to a pool. Every form means the same, so that whichever compiles is right. Repairs that turn
out not to be needed are taken back.

Before a class goes to a pool, another way to write the program is tried
([`other.rs`](../crates/central/src/other.rs)): its objects are named by their position in the one list
that has them, by their key in a map, or by where they were given to. If that does not do and the class
goes to a pool after all, the program goes back to the one before the first way that was for this class,
and keeps the ways that were for others before it: each is remembered with the class that it was for and
with what had been tried until then. A way that follows an object to where it was given is looked at
again, since it can be another one for objects in a pool. Where a draft by itself puts objects in a pool,
this is asked before rustc is.

In a program of more than 100 methods, a decision has only those functions written again that it can
matter to ([`afresh.rs`](../crates/central/src/afresh.rs)), on all cores
([`together.rs`](../crates/central/src/generate/together.rs)): decisions are only ever added, so that
what each core found out can be joined. In a large program, the first draft also says which fields
nothing reads, before rustc is asked at all. rustc sees such a program with the bodies left blank that it
had nothing against before, unless the function names something that has another head now, and
without such functions that nothing else names
([`known_bodies.rs`](../crates/central/src/oracle/known_bodies.rs)). It sees all of it before the
program counts as accepted. The complaints that are left after a few rounds without
progress become `todo!`s ([`left.rs`](../crates/central/src/left.rs)). What such a function would do
is still known, so that the rest of the program is written as if it were there.

**The accepted text is made to read well** (`generate/`), by steps that look at the tree of the text by way of
one walk ([`visit.rs`](../crates/central/src/visit.rs)) and change the text itself: tests of what an object is become patterns
([`arms.rs`](../crates/central/src/generate/arms.rs)), patterns that are tried one after the other on the
same value the arms of a `match` ([`chained.rs`](../crates/central/src/generate/chained.rs)), an object of
a known kind that a function asks
for one part after the other is taken apart once, `let Order::Timer { rounds, then, .. } = &*order else
{ unreachable!() };` ([`unpacked.rs`](../crates/central/src/generate/arms/unpacked.rs)), a function that takes everything and uses one
field takes that field, `fn is_adult(&self, people: &[Person])`
([`narrowed.rs`](../crates/central/src/generate/narrowed.rs)), what nothing uses
goes: the parameters that a function never reads, at every place that calls it, those that get the same
constant in every call ([`spared.rs`](../crates/central/src/generate/spared.rs)), functions that do nothing
or only hand on what they are given ([`aliases.rs`](../crates/central/src/generate/unused/aliases.rs),
[`passes_on.rs`](../crates/central/src/generate/passes_on.rs)),
constructors that only put it into fields, which the caller names instead,
`Buff { name, speed: row.int("Speed")?, .. }`
([`constructors.rs`](../crates/central/src/generate/unused/constructors.rs)), the same for a chain of calls
such as `Config::new(wait).with_speed(4).with_dash()`, and what was only worked out for them ([`unused.rs`](../crates/central/src/generate/unused.rs)); what all
callers of a function read for it from the same place, it reads itself
([`itself.rs`](../crates/central/src/generate/itself.rs)): `self.place(x, y)` for
`self.place(self.grid.width, x, y)`; a value has
one name, where `let unit = target;` gave it a second one
([`repeated.rs`](../crates/central/src/generate/repeated.rs)), and of `let run_action = &run.action; .. let
push = run_action;` it keeps the shorter one ([`same.rs`](../crates/central/src/generate/same.rs)), and
`target2` is `target` where nothing needs
the other any more, as `unit_shot_speed` is `speed` where nothing else has that name
([`one_name.rs`](../crates/central/src/generate/one_name.rs)), and what was `this` is
called after what it is ([`this.rs`](../crates/central/src/generate/this.rs)); a queue that is
used at one end is a `Vec` ([`stacks.rs`](../crates/central/src/generate/stacks.rs)), names follow what
things are ([`named.rs`](../crates/central/src/generate/named.rs)). What may not be there is taken out
once, by `if let Some(engine) = &mut self.engine` or with a name for the rest of the function
([`outright.rs`](../crates/central/src/generate/outright.rs)), or by a method if many functions take it
as given ([`certain.rs`](../crates/central/src/generate/certain.rs)); what is only taken for granted is so
once, `let target = target.unwrap();`, where it is needed first
([`assured.rs`](../crates/central/src/generate/assured.rs)), or named by the test that asks whether it is
there ([`sure.rs`](../crates/central/src/generate/sure.rs)): `if let Some(target) = target && self.near(target)`.
Where the test leaves if it is not there, what comes after it has it by that name
([`guarded.rs`](../crates/central/src/generate/guarded.rs)): `let Some(action) = &data.on_hit else { return };`.
In the same way, code that knows what
kind a thing is of has a name for what only that kind has: `match &mut entity.kind { Kind::Shot(shot) =>
shot.speed = 0, .. }`; and a question that comes again and again, `matches!(unit.kind,
Kind::Tower(_))`, is a method, `unit.is_tower()`
([`which.rs`](../crates/central/src/generate/which.rs)). A struct whose fields nearly all
begin the same everywhere gets a `new` for them ([`usual.rs`](../crates/central/src/generate/usual.rs)), and
so does one of dozens of fields for what most of those begin with, `Unit { name, ..Unit::new(kind) }`,
and what an object is given right after that goes into it at once: `Self { side: -1, ..Self::new(name) }`
([`whole.rs`](../crates/central/src/generate/whole.rs)). What is found by way of several lists, as in
`bodies[units[order.owner].body]`, gets a name for as long as nothing in between can change it, the
functions that are called there included ([`steady.rs`](../crates/central/src/generate/steady.rs)), and
so does what an object shares with others, `let data = &units[id].data;`, or a clone of the `Rc` where
that is needed for longer than the units can be lent; if
many functions go such a way, it is a method, `self.body(order)`
([`through.rs`](../crates/central/src/generate/through.rs)); and
statements in a row that are about one element of a list have it as `let unit = &mut self.units[id];`
until something else needs the list, or `let run = self.runs[id].hunt_mut();` if they are about what is only
there for one kind of them ([`elements.rs`](../crates/central/src/generate/steady/elements.rs)). In the end, a part that only the
next statement uses, and once, has no name: `self.units[id].step()`
([`lone.rs`](../crates/central/src/generate/lone.rs)). What was copied only to look at it is lent,
wherever rustc agrees now that each function takes no more than it needs
([`uncopied.rs`](../crates/central/src/generate/uncopied.rs)), and what is copied out of something that
is not used again is moved, after what still asks it for something: `self.length = line.len();` comes
before `self.line = line;` ([`goes_last.rs`](../crates/central/src/generate/goes_last.rs)). What is looked up after a test of
whether it is there is looked up once, `let Some(name) = all.get(key) else { return };`
([`looked.rs`](../crates/central/src/generate/looked.rs)); the parts of a text come with the question
that is asked about it, `if let Some(rest) = line.strip_prefix("#")` and `line.split_once(':')`
([`stripped.rs`](../crates/central/src/generate/stripped.rs)); and what is made of a value that may be missing
is made with `map`, `then` and their like ([`maybe.rs`](../crates/central/src/generate/maybe.rs)). The
objects that live in such a list are made like any others, and one function puts them there:
`self.add_view(View::new(name, side))` ([`added.rs`](../crates/central/src/generate/added.rs)), which
code that did so itself calls as well, and which there is where the same empty list is added in three
places or more ([`adders.rs`](../crates/central/src/generate/adders.rs)); one of
many values has each with its name where it is made, and those that are empty at first in
`..Default::default()` ([`fields.rs`](../crates/central/src/generate/fields.rs)), and names those that it
adds to another object, `Config { key, range, ..Config::for_unit(data) }`; a value that is only there to go into an object
stands in it ([`placed.rs`](../crates/central/src/generate/placed.rs)); one that has most of
what another one has takes over that, `Ability { charges, ..ability }`. Constructors that fill
in the same for several kinds are one with a table ([`alike.rs`](../crates/central/src/generate/alike.rs)),
and functions that have become the same are one ([`twins.rs`](../crates/central/src/generate/twins.rs)). A
choice within a test is one more test, and a turn or a block that ends by itself does not say so
([`tails.rs`](../crates/central/src/generate/tails.rs)). What still takes more words than it needs is said
plainly ([`plainly.rs`](../crates/central/src/generate/plainly.rs)): `assert!(x > 0, "..")`,
`level.clamp(1, 9)`, `matches!(kind, "a" | "b")`, a table of bytes that are letters is `*b"ACGT"`
([`spelled.rs`](../crates/central/src/generate/spelled.rs)), and nothing stands for what an `if false`
holds. Variables that each way of a choice fills in get their values from it
([`branches.rs`](../crates/central/src/generate/branches.rs)),
`let (x, y) = if near { (a.x, a.y) } else { (b.x, b.y) };`, and three or more tests of one value against
constants are a `match` ([`selected.rs`](../crates/central/src/generate/selected.rs)). An arm that only
leaves has no braces, `']' => return true,`
([`unbraced.rs`](../crates/central/src/generate/unbraced.rs)). Rustc is asked about what comes of all steps
at once. For the functions that it does not take like that, all of them together, a search finds the step
that each fails after, and they go through the others without it, or with it in those of their blocks
where it is fine, if its places have nothing to do with each other
([`stepped.rs`](../crates/central/src/oracle/stepped.rs)); one that a step makes something of which is
not Rust at all does without that step at once. At the end, each long arm of a `match` in a
function of a hundred lines or more becomes a function, `Step::Wait { time } => self.run_wait(*time, clock)`;
the types of what it is given are asked of rustc ([`apart.rs`](../crates/central/src/generate/apart.rs)).
What a function tries before it looks at how that went is a function, too: `match self.try_transfer(sum)`.
A failure holds what its message is made of, and its `Display` has the words
([`displayed.rs`](../crates/central/src/generate/displayed.rs)): `Err(Error::Missing { field })`.
rustfmt and clippy's own suggestions come after that, if they are installed; a statement with a text in it
that is too long for a line is laid out as if the text were short. A suggestion that the program
does not build with is found by the function that the error is in, all such functions at once. Some of the
steps come once more at the end, for what the suggestions have made simpler, and with them those that would
be in the way of others earlier: a function owns what it makes, `let mut game = Game::new();`, and lends it,
`play(&mut game)` ([`owned.rs`](../crates/central/src/dressed/owned.rs)); a loop takes a list that nobody needs
after it, `for word in words` ([`loops.rs`](../crates/central/src/dressed/loops.rs)); a place is used before it
is counted on ([`counted.rs`](../crates/central/src/dressed/counted.rs)); what a program
says again and again where a field has nothing is a method of that name
([`defaulted.rs`](../crates/central/src/generate/defaulted.rs)): `account.name()`; and a number is in base 16
where the source has it so ([`numbers.rs`](../crates/central/src/dressed/numbers.rs)). Of a large program, clippy
sees all at first and at the end, and in between what it does not know yet. If all of the text does not
build in the end though the parts did, what made it so is done again with rustc looking at everything
each time.

The last touches need no word of rustc's ([`dressed.rs`](../crates/central/src/dressed.rs)). Until then, some
things look the same everywhere, so that the steps can go by them: what a closure gets is `it`, and what a
constructor makes is `this`. Now each has a name for what it is, `units.iter().any(|unit| unit.near)`
([`closures.rs`](../crates/central/src/dressed/closures.rs),
[`plain.rs`](../crates/central/src/dressed/plain.rs)). What is looked up and then left without is asked for in
one statement, `let Some(address) = order.address.as_ref() else { return };`
([`found.rs`](../crates/central/src/dressed/found.rs)). A variant with one part has a name for it only if that
says something, `Num(i32)` but `Expired { minutes: i32 }`
([`variants.rs`](../crates/central/src/dressed/variants.rs)); a type stands next to what is implemented for it,
in one `impl` that starts with the functions that make one
([`order.rs`](../crates/central/src/dressed/order.rs)), can be shown with `{:?}` if all that is
in it can ([`derives.rs`](../crates/central/src/dressed/derives.rs)), and is made with its parts in their
order ([`fields.rs`](../crates/central/src/dressed/fields.rs)). A function that looks at the bytes of a text at
several places has them as `bytes` ([`bytes.rs`](../crates/central/src/dressed/bytes.rs)). Blocks of ten lines or more have empty lines
between their parts, by the kinds of the statements and by whether the next one uses what the ones before it
have made ([`paragraphs.rs`](../crates/central/src/dressed/paragraphs.rs)).

A program of more than about 1,200 lines that is written to a project is in several files, each about
one subject ([`files.rs`](../crates/central/src/files.rs)). They follow from who names whom in the Rust,
and not from the classes and packages of the program: a function goes to what uses it or to the type
that it is about, and the methods of a type that is larger than a file go to the subjects that they
belong to. A file has up to about 500 lines, and is called after its main type, or after the word that
its types or functions have in common. A constant that many files use is in `main.rs`. Where there are more than 24, those that have the most to do with
one another share a directory, which is called after the one that the others name the most: `battle.rs`,
`battle/launch.rs`, `battle/impact.rs`. `--one-file` keeps all in `main.rs`, as does printing.

A helper is written only for what Rust's library has no equal of, into `support.rs`, and only those
that the program uses. Most programs have none.

## What has no counterpart

A construct that Core cannot say, or that the central layer cannot write, stands in the output as
`todo!("java.lang.Runtime.exec")`, and the end of the run lists each with its file and line. The rest
of the program is ported, so that what is left is a list of things to do by hand. `--strict` refuses
such a program instead.

Reflection and programs that need the inside of large libraries are left open that way. How
far a program comes depends on how its objects are tied together: programs of a few thousand lines
mostly come out whole; in one of tens of thousands, where most objects know each other, the
borrow checker can have more complaints than the repairs above settle, and a few functions stay open.

### Threads

Threads, the tasks of an executor and `CompletableFuture`s become one `thread::scope` where the method
that starts them also waits for them: it reaches from the first start to the first wait. What a task
gives is the value of the scope. Such a thread borrows what is around it, so that nothing needs an
`Arc` for its sake; what several objects hold is in one. The atomic numbers of a program with threads
are Rust's, and each change of one is one operation.

What several threads have and one of them changes is behind a `Mutex`, whichever locks the program
takes for it: a local, an object, a static, or a single field where the threads share the object that
starts them. Everything takes the lock for a statement, and a `synchronized` block, a `synchronized`
method or what stands between `lock()` and `unlock()` takes all the locks that it needs for the whole of
it, always in the same order. Before the threads start and after they have ended there are no locks, and
where each thread of a loop writes to a place of its own in an array, there is none at all.

Where threads wait for something in an object, `while (count == 0) wait();` or with a `Condition`, all
that changes in it is behind one `Mutex`, with a `Condvar` beside it
([`waits.rs`](../crates/central/src/waits.rs)): `count = self.changed.wait(count).unwrap();`. The
library's queues between threads, its latch and its semaphore are such classes, written in the
language of the program ([`frontends/java/library`](../frontends/java/library)).

Threads that run on where their method ends, those that wait for an object from outside of its class,
and those that could wait for one another's locks for ever, stay open.

## What the Python front end takes

Programs as people write them, with annotations or without: functions with defaults, named arguments and
`*rest`, functions inside of functions, lambdas, generators, `lru_cache`; classes with inheritance, properties,
class and static methods and operators of their own, `@dataclass` with `field(..)`, `NamedTuple`, `Enum`,
`ABC`; comprehensions, slices, unpacking, chained comparisons, `:=`, `match`, `with open(..)`, exceptions
of the program's own; f-strings with formats; and of the library `argparse`, `collections`, `copy`, `functools`, `heapq`,
`itertools`, `math`, `operator`, `random`, `re`, `statistics`, `string`, `sys` and `time`, as far as programs
commonly use them. The modules of a program that lie beside its first file are read with it.

**Types** come from how the program uses its values. It is read again and again, and each reading knows what
the ones before have found, until nothing new is found:

- What two places share, such as an argument and its parameter, has one type. An `int` that meets a `float` is
  one, and a value that can be `None` is optional.
- A function that is called with values of several types is read once for each. Readings that come to the same
  are one function.
- A list that stands for several things of fixed kinds, `[name, 3]`, is a tuple.
- What still has no type, or two that nothing covers, is refused with its line: a list of numbers and texts, a
  function that nobody calls and that has no annotations is left out.

**What the program says in Python's way, Core says plainly.** [`modules.py`](../frontends/python/modules.py) makes
one tree of all modules, [`plain.py`](../frontends/python/plain.py) writes generators as functions that give a list,
or, if they never end, as classes with a method for the next value, a memo as a map that is handed on, and
`nonlocal` as a class that holds the state; [`settled.py`](../frontends/python/settled.py) takes out parameters that
nobody gives, as in `main(argv=None)`; [`managed.py`](../frontends/python/managed.py) writes `with` over the
program's own managers as `try` and `finally`; [`heaps.py`](../frontends/python/heaps.py) finds the lists that are only used
as heaps, which are `BinaryHeap`s; [`command.py`](../frontends/python/command.py) reads what `argparse` is told,
which becomes a struct for the crate `clap`.

**Where Python means something else than Rust**, the port follows Python: `//` and `%` round down, negative
positions count from the end, a default of a parameter is made once, a function that is kept sees what its variables
hold later, `and` and `or` give one of their values, `dict`s keep the order of their keys, and `round` goes to the even
neighbour. These differ:

- An `int` has 64 bits. The program stops where they do not do; it never goes on with a wrong number.
- A file that is written gets its text at the end of its `with`.
- The help and the errors of a command line are those of `clap`.
- `sum` of floats does not make up for the digits that are lost on the way, and the order of a `set` is another.
- `str.center` puts a space that is left over on the right, as `f"{text:^9}"` does; Python's own puts it on the
  left where the width is odd.

**Refused** are `eval`, `getattr` with a name that is not a constant, changing classes at run time, containers of
values with nothing in common, `async`, multiple inheritance, and modules that are neither the program's nor among
those above. So is a program whose types do not settle after a number of readings. Programs that show what is still
missing, such as `datetime`, `csv`, `json`, `fractions`, decorators of the program's own and integers of any size,
are in `corpus/python/next`.

## An example

```python
def last_word(text: str) -> str:
    words = text.split()
    return words[-1] if words else "nothing"


print(last_word("the quick fox"))
```

is, in short, two static methods of the class `program`:

```
last_word/1(text: Str) -> Str
    Let words: List<Str> = str.words(text)
    Return not is_empty(words) ? list.at(words, -1) : "nothing"
main/0()
    out.println(program::last_word/1("the quick fox"))
```

and comes out as

```rust
fn last_word(text: &str) -> String {
    let words = text.split_whitespace().map(str::to_string).collect::<Vec<_>>();
    if words.is_empty() { "nothing".to_string() } else { words[words.len() - 1].clone() }
}

fn main() {
    println!("{}", last_word("the quick fox"));
}
```

To see it for any program:

```bash
python3 frontends/python/python_frontend.py program.py > program.json
target/debug/central program.json                 # prints main.rs
target/debug/central program.json --crate out/    # writes a Cargo project
```

## Adding a language

1. Write a program that prints Core for one source file, and takes `--batch DIR FILE...` to write
   `DIR/NAME.json`, or `DIR/NAME.err` with the reason, for many. Take the parser that the language brings
   along: Java's front end is one file on javac's trees, Python's one on `ast`.
2. Put test programs into `corpus/LANGUAGE/`, and tell
   [`scripts/central-check.py`](../scripts/central-check.py) of the set, the files' ending, and how
   to run the front end (`SETS`, `ENDINGS`, `language`, `lower_new`). The check runs each
   program in its own language and compares what the Rust does, by meaning: numbers by value,
   and the text of containers whatever its quotes.
3. Start with functions, numbers, texts, lists and maps, and refuse the rest. With types in the source this
   is most of the work done. Without them the inference is the larger half: keep it apart from the lowering,
   and let the lowering ask it for the type of a place, so that both can run until nothing changes.
4. What the language only writes in a shorter way, take apart on its own tree before the lowering, so that
   the lowering has one form of each thing.
5. An operation that is missing is first put together from those that are there. One that Rust has a
   better word for is added to the central layer, under a name that says what it does and not whose
   it is.

```bash
scripts/central-check.py python              # the Python programs
scripts/central-check.py targets programs    # Java programs
```

## How it is tested

[`scripts/central-check.py`](../scripts/central-check.py) runs each test program in its own language
and as Rust. A program passes if both print the same, or if what differs means the same: the order of
a hash map, the last digit of a number. `cargo test -p central` runs it on the programs of `corpus/`
and `targets/`: all of some sets have to pass but those in
[`not-yet.txt`](../crates/central/tests/programs/not-yet.txt), which says what stands in their way, and
of `corpus/features`, `corpus/whole-program` and `corpus/threads`, which test the exact translator's
whole reach, those in [`passing.txt`](../crates/central/tests/programs/passing.txt). `CENTRAL_LISTS=write` runs every program
and writes both lists anew.

[`scripts/central-benchmark.py`](../scripts/central-benchmark.py) measures time, memory and size of the
programs of `corpus/benchmarks` as Java and as Rust.

[`tools/ports/port.py`](../tools/ports/port.py) ports real projects, from small libraries to a simulator
of 70,000 lines, and compares them with Java. How they do, and what is open, is in
[porter-plans.md](porter-plans.md).
