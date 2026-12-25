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

The promise is about meaning: the Rust does what the program does. Where a language leaves something
open, or where only the look of the output is concerned, Rust's way is taken: the order of hash maps
and sets, how a floating-point number is printed, its last digit. Texts count characters.

## What a front end gives

One JSON object, the `Program` of [`ir.rs`](../crates/central/src/ir.rs), which is the whole
interface; its types are the reference. Python's:

| Field | What it says | Python |
|---|---|---|
| `language` | a name, for messages | `"python"` |
| `overflow` | what `+` does past the end of a number's range | `"Trap"`: `int` is `I64`, and the program stops where 64 bits do not do |
| `manner.texts` | how missing values and containers look as text | `"Literal"`: `["a", 1]`; Java's is `"Bare"`: `[a, 1]` |
| `entry` | the class and the method to start with | the module's own statements, as `main/0` |
| `failures` | the program's exception for each failure of an operation | `"Index": "IndexError"`, `"Key": "KeyError"` |
| `messages` | what those say; `{}` is the value they are about | `"Index": "list index out of range"` |
| `names` | what the program calls plain types | `"I64": "int"` |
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
Where languages differ in meaning, the names do too, and the front end takes the one it means:

| | from the start | from either end, or rounding down |
|---|---|---|
| element, part | `list.get`, `list.set`, `str.char_at`, `str.sub` | `list.at`, `list.put`, `str.at`, `list.slice`, `str.slice` |
| division | `Binary` with `Div`, `Rem` | `math.floor_div`, `math.floor_mod` |

**What objects are asked for has fixed names.** The methods `toString/0`, `equals/1`, `hashCode/0`
and `compareTo/1` are what texts, comparisons and collections ask of an object, and `literal/0` is
its text in a container. Python's `__str__`, `__eq__`, `__hash__` and `__repr__` get these names, and
so do the methods that `@dataclass` makes. `Record` is the kind of a class that is compared by its
fields.

**What it cannot say, it refuses**, with the construct and its line. A front end never guesses.

## What it need not think about

Ownership, borrowing, lifetimes, `Option`, `Result`, `usize`, enums for class hierarchies, where a
shared object lives, whether a loop becomes an iterator, which names a tuple's parts get, the names of
types and functions in Rust. All of that is found from Core, and rustc checks the result before it is
given out.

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
fn last_word(text: &'static str) -> String {
    let words = text.split_whitespace().map(str::to_string).collect::<Vec<_>>();
    if !words.is_empty() { words[words.len() - 1].clone() } else { "nothing".to_string() }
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
   `DIR/NAME.json`, or `DIR/NAME.err` with the reason, for many.
2. Put test programs into `corpus/LANGUAGE/`, and tell
   [`scripts/central-check.py`](../scripts/central-check.py) of the set, the files' ending, and how
   to run the front end (`SETS`, `ENDINGS`, `language`, `lower_new`). The check runs each
   program in its own language and compares what the Rust does, by meaning: numbers by value,
   and the text of containers whatever its quotes.
3. Start with functions, numbers, texts, lists and maps, and refuse the rest.
4. An operation that is missing is first put together from those that are there. One that Rust has a
   better word for is added to the central layer, under a name that says what it does and not whose
   it is.

```bash
scripts/central-check.py python              # the Python programs
scripts/central-check.py targets programs    # Java programs
```
