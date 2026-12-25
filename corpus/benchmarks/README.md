# Benchmark programs

Ordinary object-oriented Java programs that run long enough to measure. Each prints a checksum and
a summary, so that a translation can be compared with Java exactly, and takes the amount of work as
its only argument.

| Program | What it does | Argument |
|---|---|---|
| `BattleSimulator` | Battles in ticks: units, buildings, projectiles that follow their target, status effects, maps by id and by name, an event list, seeded random numbers | battles, 500 |
| `PathFinder` | Shortest paths over grids of terrain, with a priority queue of nodes that point back at the node before | maps, 12 |
| `LogAnalyzer` | Writes and reads log lines, counts and groups them in maps, and prints sorted reports | rounds, 10 |
| `OrderBook` | A market: orders match by price and age in sorted maps of queues, accounts settle, a stream sorts the report | orders, 2,000,000 |
| `ChessMoves` | Generates chess moves from a class for each piece, plays them and takes them back, and searches for the best | positions, 24 |
| `ScriptRunner` | A lexer, a parser and an evaluator for a small language: a tree of records, nested environments of variables | rounds, 400 |

`scripts/central-benchmark.py` builds each as Java, with the old translator and with the central
layer, checks that all print the same, and shows for each:

- **user**: processor time of the default amount of work, the best of several runs.
- **warm**: the time of twice the work less that of the work itself, which leaves out starting and,
  for Java, most of the compiling.
- **peak** and **peak x2**: the most memory held, for the work and for twice the work. Memory that
  grows with the work shows here.
- **binary** and **lines**: the size of the stripped program and the lines of its source.

Other programs on the machine change the times: compare the best of many runs, or count
instructions with `valgrind --tool=callgrind`.
