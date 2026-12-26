# The porter: where it stands and what is open

How the porter works is in [central-layer.md](central-layer.md). This page is for whoever goes on with
it: what it is to become, how good it is on real programs, which work lies on which branch, and what
comes next. Everything under "Plans" is not done yet.

## What it is to become

A program goes in, in Java, Python or a language with a front end of its own to come, and out comes Rust
that looks as if someone had written it for that program alone: flat, short, idiomatic, fast and small
in memory, ready to be polished. This decides what to do where there is a choice:

- It is no translation of functions and classes one by one, and nothing of the language it came from
  shows: no comments carried over, no modules in the shape of packages, no helpers that recode the
  library of Java. What Rust or a well-known crate has is used as it is there.
- It need not be exact to the bit. The order of a hash map, the look of a floating-point number and the
  words of a message may differ. What the program does may not: counts, results and decisions are the
  same.
- Every improvement is a general rule with a test program. There is never a case for one project, class
  or method by its name.
- Porting is quick itself, also for large programs.

## Where it stands

`leaner-code` is ahead of `main` and is what to go on from. On it the 286 unit tests pass and clippy is
clean. Its full check over all sets has not been run to the end since the last branches came in, nor has
the battle simulator been ported with them: do both before it goes into `main`. The last full check, on
an earlier state (c4b9239), had 1,131 of 1,360 programs right; the other 229 are for the most part of
sets that test the exact translator's reach.

[`tools/ports/port.py`](../tools/ports/port.py) fetches real projects at a fixed revision, ports a
program that uses each, and compares it with Java. Known results:

| Project | Result |
|---|---|
| crforge (`fight`), a battle simulator, 70,000 lines within reach of `main` | same as Java, no `todo!`: 61,400 lines, 0.14 s against Java's 3 s and more (at 59c34cf, before `renewed.rs`, `paired.rs` and the last merges) |
| commons-lang (two programs), commons-codec, commons-cli, t-digest, exp4j, JAMA, java-diff-utils, qrcodegen, javaluator, commonmark | same as Java, no `todo!`, each when it was last run; of these only exp4j was run again after the last merges |
| chesslib, Lox, commons-csv | same as Java, no `todo!`, not run again after the last merges |
| minimal-json | same as Java, with one `todo!` that is not reached: `indexOf` of an object that several places share, by its own `equals` |
| re2j | same but for the position after an emoji |
| sql-formatter | differs: patterns with `\k<name>`; `more-projects` has a repair that is not tested |
| jbox2d | ports with 3 places open; not run yet |
| jsoup, 31,000 lines | a first draft of 22,200 lines with 10 `todo!`s in 220 s; the rounds with rustc have not been run to the end |
| javac (parser and printer), 197,000 lines | not ported whole: 53 places open at the last count, 33 of them collections that go by the program's own `equals`, for which there is a rule now |
| snakeyaml-engine | refused: `getClass` as a key, a subclass of `IdentityHashMap`, a `Queue` of its own |
| luaj | refused: `Class.forName` |
| jzlib, zxing, brotli, jmustache, t-digest by trees, poly2tri, commons-io, xz | not tried to the end |
| TheAlgorithms/Java (`algorithms`) | 53 of 63 programs with a `main`; of its JUnit classes 554 of 589 |

javac is not in the script's list: `tools/ports/javac/rename.py` gives its packages other names, so that
they are an ordinary program for `demo/PrintTree.java`, and the front end needs `--add-exports` of the
JDK's internal packages that it uses.

## Branches with work that is not merged

Each is one area. What is marked "not built" was pushed as it stood: it has never been compiled as a
whole, so it begins with `cargo check -p central`. All of them need the unit tests, clippy and
`scripts/central-check.py targets programs porter` before they are merged, and the base has moved since.

| Branch | What it has | State |
|---|---|---|
| `plainer-ports` | short names judged by what is in scope, `let .. else` after a test that leaves, `..base` written out, equal constants once, a `match` for three tests of one value, less that functions are handed | 9 commits; builds, 288 unit tests pass; the last one (`adders.rs`) has no program that shows it |
| `real-errors` | methods with several failing calls give a `Result` and use `?`, texts of errors in `Display`, values that may be missing read once, kinds used one at a time as structs of their own | 4 commits; builds, 7 programs right; `there/start.rs` is not built. The riskiest part is a `finally` that prints after a null failure (`minds` in `failures.rs`) |
| `borrowing-structs` | short-lived objects that borrow, `struct Words<'a>`, and `Rc` for shared settings | 3 commits; the second was tested with `porter`, the last (`-> Steps<'_>`) was not |
| `faster-ports` | pools asked about after the first draft, without starting again; `same` one function at a time | 4 commits; 247 unit tests, `targets` 27 of 28, `programs` 46 of 48; the last one needs a test and a paragraph in the docs |
| `fewer-casts` | numbers that count or index become `usize`; `saturating_sub`; positions instead of -1 | 43108e1 was built, with 9 programs right; 59b1655 was not. Two trial switches, `CENTRAL_ONCE` and `CENTRAL_NO_MAPS`, have to go |
| `silent-differences` | repairs of wrong results (below), 9 programs | not built |
| `more-projects` | bytes as `u8` and `*b"ABC"`, `MessageDigest`, constants by name in a `match`, 9 programs | not built; its tip is one commit on top of what is merged |
| `python-programs` | generators, `argparse`, several modules, `NamedTuple`, `itertools`, heaps, ... | not built; 11 of its 12 new programs in `corpus/python/next` pass the front end |
| `reads-like-rust` | empty lines between parts, `Debug`, names of closures, an `impl` beside its type, order of fields, hexadecimal numbers (`dressed.rs`) | not built since its merge; the text steps were tried on 1,167 ports, of which rustc takes 1,166 |

An order that keeps conflicts small: `more-projects`, `silent-differences`, `plainer-ports`,
`real-errors`, `borrowing-structs`, `faster-ports`, `fewer-casts`, `python-programs`, and
`reads-like-rust` last, since it touches the look of everything.

## Wrong results that are known

These matter most: the port runs and says something else than Java. `silent-differences` has a repair for
the first group, not built yet.

- `stack.peek().total += leave().total`, where the call changes the stack: the receiver is found last.
- `sb.append("(").append(cell())`, where `cell()` appends to `sb` itself.
- `Stream s = list.stream().map(f); list.add(7); s.toList()`: the stream runs too early.
- `Box(int n) { if (n < 4) n = 4; this.n = n; }` keeps the `n` that was given, and
  `Box(int n) { size = n; if (n < 3) size = 3; asked = n; }` gives `asked` 3.
- `void leave() { current = next; left++; }`, called as `current.leave()`, counts on the wrong object.
- `if (at != null && skip()) return at == null ? "end" : at.text;`, where `skip()` clears `at`, panics.
- The default method of a farther interface wins; a field is set after `all.add(this)` in a constructor;
  a sorted set keeps the last of equal elements; `Arrays.asList(1).add(2)` succeeds.

Without a repair:

- `(lo + hi) / 2` becomes `i32::midpoint`, which does not wrap. `polish.rs` should refuse that change of
  clippy's for signed numbers.
- `split("\\s+")` with an empty first part, `split` of a text of separators only, and `$` before a last
  line break.
- `==` on containers one of which may be missing compares what is in them.
- `Math.min` and `Math.max` with NaN and -0.0, and `equals` of boxed floating-point numbers.
- `if (n != null && (n = n.next) == null) use(n)`: by reading, not tried (`narrows` in `infer.rs`,
  `assume` in `bounds.rs`, `learn` in `missing.rs`).
- To decide: ties in a `PriorityQueue`, `s == new String("hey")`, `Character.isDigit` beyond ASCII.

## Plans

In the order of what they give to a large port. The numbers are those of the battle
simulator.

1. **Objects owned by their owner instead of pools.** Pools with numbers (`world.units[id]`) are what
   shows most that a program was ported. `renewed.rs` and `paired.rs` take parts of an entity out of
   pools. Left are records that bundle an entity with its parts, which should lose the fields that all
   lead to the entity (`belongs.rs` for `ClassKind::Record`, where the record is not compared or printed
   whole), lists of ids that could be the elements, and a function value that is always the same one,
   which should be called directly. `--explain` prints `several holders: ...` for each class with the
   reason, and `... stay two, since ...` for each pair that `paired.rs` leaves alone.
2. **Fewer functions that are handed the whole world.** 281 of 2,406 functions take it, and 79 have
   eight parameters or more. Those with more than 150 lines should fall into parts.
3. **`unwrap` and `unreachable!()`.** 613 and 293. 142 of the first are results that nobody catches
   (`real-errors`), and about 250 of the second are accessors of enums whose kind is known.
4. **Speed.** The battle takes about 10 minutes of one core and 1 GB of memory, of which the rounds with
   rustc are the larger part. Next are the three passes over all steps in "names and constructors"
   (about 64 s) and "what the program does without".
5. **Further projects**, one at a time, each with general rules for what stops it: the table above, from
   the top.
6. **Another language.** Python shows that a front end is enough; the next one should need no change in
   the middle.

## Working on it

- `central PROGRAM --explain --crate DIR` prints what is decided and how long each step takes.
  `CENTRAL_WHY=FILE` writes why each value may be missing, `CENTRAL_STEP=NAME` runs one text step on a
  Rust file, and `CENTRAL_CHECKED=DIR` keeps rustc's answers between runs.
- What changes the meaning has to be right by itself: rustc proves borrows and types, not results. A
  step on the text that rustc refuses is dropped for that function only.
- Before a merge into `main`: the unit tests, clippy, and the full check, which is
  `scripts/central-check.py` with all sets and the programs of `passing.txt`; after larger changes also
  `tools/ports/port.py fight`.
- When branches meet, the conflicts are nearly always two additions at one place, and both stay.
  `passing.txt` is the union of both, sorted.
