"""What the standard library of Python has: patterns, files, the input, texts laid out by `%` and `format`."""
import ast
import re
import re._parser as grammar
import string

from command import PARSER, Commands
from scopes import Refused, names
from shapes import BOOL, FLOAT, INT, NONE, T, show

MATH = {"math.sqrt": "math.sqrt", "math.sin": "math.sin", "math.cos": "math.cos", "math.tan": "math.tan",
        "math.atan": "math.atan", "math.atan2": "math.atan2", "math.asin": "math.asin", "math.acos": "math.acos",
        "math.log": "math.log", "math.log10": "math.log10", "math.exp": "math.exp", "math.hypot": "math.hypot",
        "math.fabs": "math.abs", "math.radians": "math.to_radians", "math.degrees": "math.to_degrees"}
NUMBERS = {"math.pi": "3.141592653589793", "math.e": "2.718281828459045", "math.tau": "6.283185307179586",
           "math.inf": "Infinity"}
TEXTS = {f"string.{n}": getattr(string, n) for n in (
    "ascii_lowercase", "ascii_uppercase", "ascii_letters", "digits", "punctuation", "hexdigits", "octdigits", "whitespace")}
FLAGS = {"I": "i", "IGNORECASE": "i", "M": "m", "MULTILINE": "m", "S": "s", "DOTALL": "s", "X": "x", "VERBOSE": "x"}
# What only asks a line for its text without its end.
ENDLESS = {"strip", "rstrip", "split"}
PERCENT = re.compile(r"%(?:\((?P<name>\w+)\))?(?P<flags>[-+ 0#]*)(?P<width>\d+|\*)?(?:\.(?P<places>\d+))?(?P<kind>[diuoxXeEfFgGcrsa%])")


# Functions of the library that are only a shorter way to say something: `{0}` is the first argument.
SHORT = {
    "math.factorial": "math.prod(range(1, {0} + 1))",
    "math.dist": "math.sqrt(sum((a - b) ** 2 for a, b in zip({0}, {1})))",
    "heapq.nlargest": "sorted({1}, reverse=True)[:{0}]",
    "heapq.nlargest key": "sorted({1}, key={key}, reverse=True)[:{0}]",
    "heapq.nsmallest": "sorted({1})[:{0}]",
    "heapq.nsmallest key": "sorted({1}, key={key})[:{0}]",
    "bisect.insort": "{0}.insert(bisect.bisect_right({0}, {1}), {1})",
    "bisect.insort_right": "{0}.insert(bisect.bisect_right({0}, {1}), {1})",
    "bisect.insort_left": "{0}.insert(bisect.bisect_left({0}, {1}), {1})",
    "itertools.pairwise": "zip({0}, {0}[1:])",
    "itertools.starmap": "[{0}(*x) for x in {1}]",
    "operator.add": "{0} + {1}", "operator.sub": "{0} - {1}", "operator.mul": "{0} * {1}",
}


class Library(Commands):
    # ---- values

    def library_value(self, name, node):
        if name in NUMBERS:
            return self.core(FLOAT, {"Float": NUMBERS[name]})
        if name in TEXTS:
            return self.word(TEXTS[name])
        if name == "sys.maxsize":
            return self.int((1 << 63) - 1)
        if name in ("sys.stdout", "sys.stderr"):
            # Which of the two it is, is all that there is to know about it.
            return self.core(T("out" if name == "sys.stdout" else "err"), "Null")
        if name == "sys.stdin":
            return self.core(T("file"), {"File": {"input": True}})
        if name == "sys.argv":
            return self.argv_list(node)
        if name in MATH and name not in ("math.atan2", "math.hypot"):
            return self.lambda_(self.as_lambda(node), [T("float")])
        raise Refused(node, name)

    def written_out(self, name, node):
        """What a function that is only a shorter way to say something stands for."""
        named = {k.arg: k.value for k in node.keywords}
        text = SHORT.get(" ".join([name, *named]))
        if text is None or any(isinstance(a, ast.Starred) for a in node.args):
            return None
        count = 1 + max(int(n) for n in re.findall(r"\{(\d)\}", text))
        if len(node.args) != count or any(text.count(f"{{{i}}}") > 1 and not isinstance(a, (ast.Name, ast.Constant, ast.Attribute))
                                          for i, a in enumerate(node.args)):
            raise Refused(node, f"{ast.unparse(node)}, with these arguments")

        def build():
            made = ast.parse(re.sub(r"\{(\w+)\}", r"__given_\1__", text), mode="eval").body
            given = {**{f"__given_{i}__": a for i, a in enumerate(node.args)}, **{f"__given_{k}__": v for k, v in named.items()}}

            class Put(ast.NodeTransformer):
                def visit_Name(self, n):
                    return given.get(n.id, ast.copy_location(n, node))

                def visit_Attribute(self, n):
                    if isinstance(n.value, ast.Name) and n.value.id in ("math", "bisect"):
                        n.library = f"{n.value.id}.{n.attr}"
                    return self.generic_visit(n)

                def generic_visit(self, n):
                    if isinstance(n, (ast.expr, ast.arg)):
                        ast.copy_location(n, node)
                    return super().generic_visit(n)
            return Put().visit(made)
        return self.made(node, "written out", build)

    def library_stream(self, name, node):
        """What a function of the library gives one after the other, if it is one that does."""
        short = self.written_out(name, node)
        if short is not None:
            return self.iterate(short)
        if name == "itertools.islice":
            x, *ends = self.one(node, 2, 4)
            s = self.iterate(x)
            low, high, by = [None, *ends, None][:3] if len(ends) == 1 else [*ends, None][:3]
            if by is not None and ast.unparse(by) not in ("1", "None"):
                raise Refused(node, "islice with a step")
            low = None if low is None or ast.unparse(low) in ("0", "None") else self.whole(low)
            if high is not None and ast.unparse(high) != "None":
                s = self.op(s["t"], "stream.limit", s, self.whole(high))
            return s if low is None else self.op(s["t"], "stream.skip", s, low)
        if name == "itertools.count":
            args = self.one(node, 0, 2)
            first = self.whole(args[0]) if args else self.int(0)
            by = next((k.value for k in node.keywords if k.arg == "step"), args[1] if len(args) > 1 else ast.copy_location(ast.Constant(1), node))
            i = f"i#n{self.number_of(node)}"
            return self.op(self.stream_type(node, INT), "stream.iterate", first, self.function_core(
                [(i, INT)], self.arithmetic(ast.Add(), self.local(i, INT), self.whole(by), node)))
        if name in ("itertools.takewhile", "itertools.dropwhile"):
            f, x = self.one(node, 2)
            s = self.iterate(x)
            return self.op(s["t"], "stream.take_while" if name == "itertools.takewhile" else "stream.drop_while", s,
                           self.lambda_(f, [self.item(s)]))
        if name == "itertools.repeat":
            x, n = self.one(node, 2)
            e = self.expr(x)
            t = self.new(node, "repeated", "list", [e["t"]])
            return self.op(self.stream_type(node, e["t"]), "stream", self.op(t, "list.copies", self.whole(n), e))
        if name == "itertools.cycle":
            s = self.iterate(self.one(node)[0])
            return self.op(s["t"], "stream.cycle", s)
        if name in ("re.finditer", "re.findall"):
            p, s = self.one(node, 2, 3)
            return self.found_all(self.pattern(p, self.flags_of(node, 2)), self.string(s), name == "re.finditer", node)
        if name in ("itertools.product", "itertools.combinations", "itertools.permutations"):
            return self.chosen(name[10:], node)
        if name == "itertools.chain.from_iterable":
            made = self.made(node, "each", lambda: ast.GeneratorExp(ast.Name("x", ast.Load()), [
                ast.comprehension(ast.Name("xs", ast.Store()), node.args[0], [], 0),
                ast.comprehension(ast.Name("x", ast.Store()), ast.Name("xs", ast.Load()), [], 0)]))
            return self.iterate(made)
        if name == "itertools.chain":
            out = None
            for a in node.args:
                s = self.iterate(a)
                if out is not None:
                    self.types.unify(self.item(out), self.item(s), node)
                out = s if out is None else self.op(out["t"], "stream.chain", out, s)
            return out
        return None

    def chosen(self, how, node):
        """The tuples of `product`, `combinations` and `permutations`."""
        args = list(node.args)
        if how == "product":
            n = next((k.value for k in node.keywords if k.arg == "repeat"), None)
            if n is not None and not isinstance(n, ast.Constant):
                raise Refused(node, "a product that is repeated a number of times that is computed")
            args = args * (n.value if n else 1)
        else:
            args, n = args[:1], args[1] if len(args) > 1 else None
            if not (isinstance(n, ast.Constant) and n.value in (2, 3)) or how == "permutations" and n.value != 2:
                if n is None:
                    if how == "combinations":
                        raise Refused(node, "combinations of no number of elements")
                    # All of them, in every order.
                    e = self.held(self.whole_list(args[0], self.new(node, "all of it", "list", [self.new(node, "one of it")]), node), node)
                    s, count = self.op(self.stream_type(node, self.item(e)), "stream", e), self.op(INT, "len", e)
                else:
                    s, count = self.iterate(args[0]), self.whole(n)
                t = self.types.round(self.new(node, "chosen", "list", [self.item(s)]))
                return self.op(self.stream_type(node, t), f"stream.{how}", s, count)
        for i, a in enumerate(args):
            if not (isinstance(a, (ast.Name, ast.Attribute, ast.Constant)) or self.is_range(a)):
                e = self.whole_list(a, self.new(a, "all of it", "list", [self.new(a, "one of it")]), node)
                e = self.held(e, node)
                self.scope[f"from#{self.number_of(a)}"] = lambda e=e: e

        def build():
            of = [a if isinstance(a, (ast.Name, ast.Attribute, ast.Constant)) or self.is_range(a) else
                  ast.Name(f"from#{self.number_of(a)}", ast.Load()) for a in args]
            count = len(args) if how == "product" else n.value
            called = [f"__{c}" for c in "abcdefgh"[:count]]
            if how == "product":
                loops = [(c, x, None) for c, x in zip(called, of)]
            elif how == "combinations" and self.is_range(of[0]) and len(of[0].args) == 1:
                last = ast.unparse(of[0].args[0])
                loops = [(c, ast.parse(f"range({f'{called[i - 1]} + 1, ' if i else ''}{last})", mode="eval").body, None) for i, c in enumerate(called)]
            elif how == "combinations":
                text = ast.unparse(of[0]).replace("#", "__")
                rest = [f"{text}[{called[i - 1]}_at + 1:]" if i == 1 else f"{text}[{called[0]}_at + {called[1]}_at + 2:]" for i in range(1, count)]
                loops = []
                for i, c in enumerate(called):
                    x = of[0] if i == 0 else ast.parse(rest[i - 1], mode="eval").body
                    loops.append((c, x, None) if i + 1 == count else (f"{c}_at, {c}", ast.Call(ast.Name("enumerate", ast.Load()), [x], []), None))
            else:
                loops = [(f"{c}_at, {c}", ast.Call(ast.Name("enumerate", ast.Load()), [of[0]], []), i and "__a_at != __b_at")
                         for i, c in enumerate(called)]
            made = ast.GeneratorExp(ast.parse(f"({', '.join(called)},)", mode="eval").body, [ast.comprehension(
                store(t), x, [ast.parse(c, mode="eval").body] if c else [], 0) for t, x, c in loops])
            for x in ast.walk(made):
                if isinstance(x, ast.Name):
                    x.id = x.id.replace("from__", "from#") if x.id.startswith("from") else re.sub(r"^__(\w+)$", r"\1#of", x.id)
                if hasattr(x, "lineno"):
                    ast.copy_location(x, node)
            return made
        return self.iterate(self.made(node, "chosen", build))

    def library_call(self, name, node):
        short = self.written_out(name, node)
        if short is not None:
            return self.called(short, effect=True) if name.startswith("bisect.insort") else self.expr(short)
        if name in ("bisect.bisect_left", "bisect.bisect_right", "bisect.bisect"):
            a, x = self.one(node, 2)
            a = self.solid(self.expr(a))
            if self.con(a) is None:
                return self.unknown(node)
            if self.con(a) != "list":
                raise Refused(node, f"{name} in {show(a['t'])}")
            x = self.held(self.expr_for(x, self.item(a), node), node)
            y = f"x#b{self.number_of(node)}"
            test = self.compare(ast.Lt() if name == "bisect.bisect_left" else ast.LtE(), self.local(y, self.item(a)), x, node)
            return self.op(INT, "list.partition_point", a, self.function_core([(y, self.item(a))], test))
        if name in ("functools.reduce", "math.prod"):
            product = name == "math.prod"
            f, x, *first = [None, *self.one(node, 1)] if product else self.one(node, 2, 3)
            s = self.iterate(x)
            item = self.item(s)
            if product:
                item = T("float") if self.con(item) == "float" else INT
                start = self.core(FLOAT, {"Float": "1.0"}) if self.con(item) == "float" else self.int(1)
            else:
                t = self.new(node, "so far")
                start = self.expr_for(first[0], t, node) if first else None
                if start is None:
                    self.types.unify(t, item, node)
                item = t
            a, b = f"a#r{self.number_of(node)}", f"b#r{self.number_of(node)}"
            each = self.item(s)
            if product:
                fn = self.function_core([(a, item), (b, each)], self.arithmetic(ast.Mult(), self.local(a, item), self.local(b, each), node))
            else:
                fn = self.lambda_(self.with_two(f), [item, each])
                self.types.unify(self.types.find(fn["t"]).args[-1], item, node)
            if start is None:
                found = self.op(self.new(node, "reduced", "opt", [item]), "stream.reduce", s, fn)
                return self.op(item, "or_empty", found, self.word("reduce() of empty iterable with no initial value"))
            return self.op(item, "stream.fold", s, start, fn)
        s = self.library_stream(name, node) if name.startswith("itertools.") else None
        if s is not None:
            if self.endless_stream(s):
                raise Refused(node, f"{name}, whose values have no end, that is kept; walk it at once")
            return self.collect(s, "into.list", self.new(node, "all", "list", [self.item(s)]), node)
        if name in MATH:
            args = [self.float(self.expr(a), a) for a in node.args]
            if name == "math.log" and len(args) == 2:
                raise Refused(node, "a logarithm to a base")
            if name in ("math.sqrt", "math.log", "math.log10"):
                return self.op(FLOAT, "float.in_domain", self.word(name[5:]), *args)
            return self.op(FLOAT, MATH[name], *args)
        if name in ("math.floor", "math.ceil", "math.trunc"):
            e = self.number(self.expr(self.one(node)[0]), node)
            if self.con(e) == "int":
                return e
            return self.cut(e if name == "math.trunc" else self.op(FLOAT, name, e))
        if name == "math.isqrt":
            return self.op(INT, "int.root", self.whole(self.one(node)[0]))
        if name == "math.gcd":
            a, b = self.one(node, 2)
            return self.op(INT, "int.gcd", self.whole(a), self.whole(b))
        if name == "collections.deque":
            args = self.one(node, 0, 1)
            t = self.container(node, "deque", ["item"])
            if not args:
                return self.op(t, "deque.new")
            s = self.stream_of(self.iterate(args[0]), self.item({"t": t}), node)
            return self.op(t, "deque.copy", self.bare(s))
        if name == "collections.defaultdict":
            t = self.container(node, "dict", ["key", "value"])
            if self.types.find(t).default is None:
                self.types.find(t).default = node
                self.types.changes += 1
            self.make_default(node, self.types.find(t).args[1])
            return self.op(t, "map.new_linked")
        if name == "collections.Counter":
            args = self.one(node, 0, 1)
            t = self.container(node, "dict", ["key", "value"])
            self.types.unify(self.types.find(t).args[1], INT, node)
            if self.types.find(t).default is None:
                self.types.find(t).default = node
                self.types.changes += 1
            if not args:
                return self.op(t, "map.new_linked")
            s = self.stream_of(self.iterate(args[0]), self.item({"t": t}), node)
            return self.op(t, "stream.collect", s, self.op(T("collector", [self.item(s), t]), "into.linked_counts"))
        if name in ("heapq.heappush", "heapq.heappop", "heapq.heapify"):
            of, *more = self.one(node, 2 if name == "heapq.heappush" else 1)
            e = self.solid(self.expr(of))
            if self.con(e) is None:
                e = {**e, "t": self.types.find(e["t"])}
                self.types.unify(e["t"], self.new(node, "heap", "list", [self.new(node, "item")]), node)
            if self.con(e) != "list":
                raise Refused(node, f"{name} with {show(e['t'])}")
            item = self.item(e)
            if name == "heapq.heappush":
                return self.op(NONE, "list.heap_push", e, self.expr_for(more[0], item, node))
            return self.op(item, "list.heap_pop", e) if name == "heapq.heappop" else self.op(NONE, "list.heap_make", e)
        if name == "sys.exit":
            return self.leave(node)
        if name == PARSER:
            return self.new_parser(node)
        if name in ("re.compile", "re.escape", "re.match", "re.search", "re.fullmatch", "re.sub", "re.split", "re.findall"):
            return self.with_pattern(name[3:], node)
        if name == "os.path.exists" or name == "os.path.isfile":
            return self.op(BOOL, "fs.exists", self.string(self.one(node)[0]))
        if name in ("os.remove", "os.unlink"):
            path = self.string(self.one(node)[0])
            self.there(path, node)
            return self.op(NONE, "fs.remove", path)
        if name in ("time.time", "time.perf_counter", "time.monotonic"):
            how = "time.millis" if name == "time.time" else "time.nanos"
            scale = "1000.0" if name == "time.time" else "1000000000.0"
            return self.binary("Div", self.core(FLOAT, {"Cast": self.op(INT, how)}), self.core(FLOAT, {"Float": scale}), FLOAT)
        if name == "time.time_ns":
            return self.binary("Mul", self.op(INT, "time.millis"), self.int(1_000_000), INT)
        if name == "sys.stdin.read":
            return self.op(self.long_type(), "input.read_all")
        if name == "sys.stdin.readline":
            return self.file_readline(self.library_value("sys.stdin", node), node, False)
        if name == "sys.stdin.readlines":
            return self.file_readlines(self.library_value("sys.stdin", node), node, False)
        if name in ("sys.stdout.write", "sys.stderr.write"):
            x, = self.one(node)
            return self.op(NONE, "out.print" if name == "sys.stdout.write" else "err.print", self.string(x))
        if name in ("sys.stdout.flush", "sys.stderr.flush"):
            return self.op(NONE, "out.flush") if name == "sys.stdout.flush" else None
        if name in ("copy.copy", "copy.deepcopy"):
            return self.copied(self.expr(self.one(node)[0]), name == "copy.deepcopy", node)
        if name == "dataclasses.field":
            raise Refused(node, "a field outside of a dataclass")
        raise Refused(node, name)

    def is_counter(self, e):
        made = self.types.find(e["t"]).default
        return made is not None and self.d.library(made.func) == "collections.Counter"

    def make_default(self, node, value):
        """What a `defaultdict` puts where nothing is."""
        f, = self.one(node)
        made = {"int": lambda: self.int(0), "float": lambda: self.core(FLOAT, {"Float": "0.0"}), "str": lambda: self.str("")}
        if isinstance(f, ast.Name) and f.id in made:
            return self.to(made[f.id](), value, node)
        if isinstance(f, ast.Name) and f.id in ("list", "set", "dict"):
            args = [self.new(node, ("made", i)) for i in range(2 if f.id == "dict" else 1)]
            t = self.new(node, "made", f.id, args)
            return self.to(self.op(t, {"list": "list.new", "set": "set.new_hash", "dict": "map.new_linked"}[f.id]), value, node)
        if isinstance(f, ast.Lambda) and not f.args.args:
            return self.expr_for(f.body, value, node)
        raise Refused(node, "a defaultdict of this")

    def default_of(self, e, node):
        """The value that reading a missing key of the dict `e` makes, if it is a `defaultdict`."""
        t = self.types.find(e["t"])
        if t.default is None:
            return None
        if t.plain:
            raise Refused(node, "a dict that is a defaultdict or a plain one")
        return self.make_default(t.default, t.args[1])

    def leave(self, node):
        """`sys.exit(x)`: a number is the program's code, a text is an error."""
        args = self.one(node, 0, 1)
        e = self.expr(args[0]) if args else self.int(0)
        c = self.con(e)
        never = T("never")
        if c == "none":
            if e["k"] != "Null":
                self.pre.append(self.stmt({"Expr": e}))
            return self.op(never, "sys.exit", self.int(0))
        if c == "str":
            self.pre.append(self.stmt({"Expr": self.op(NONE, "err.println", self.long(e))}))
            return self.op(never, "sys.exit", self.int(1))
        if c == "opt":
            if self.con(self.types.arg(e["t"])) != "int":
                raise Refused(node, f"sys.exit of {show(e['t'])}")
            return self.op(never, "sys.exit", self.op(INT, "or_else", e, self.int(0)))
        return self.op(never, "sys.exit", self.number(e, node))

    def copied(self, e, deep, node):
        """`copy.copy(e)`; a deep copy is the same where the parts cannot change."""
        e = self.solid(e)
        c = self.con(e)
        if c in ("int", "float", "str", "bool", "none", None):
            return e
        steady = {"int", "float", "str", "bool", "none", None}
        inner = [a for a in self.types.find(e["t"]).args]
        if deep and c == "list" and self.con(inner[0]) not in steady:
            p = f"it#y{self.number_of(node)}"
            of = self.copied(self.local(p, inner[0]), True, node)
            s = self.op(self.stream_type(node, inner[0]), "stream", e)
            made = self.op(s["t"], "stream.map", s, self.function_core([(p, inner[0])], of))
            return self.collect(made, "into.list", e["t"], node)
        if c in ("list", "dict", "set") and (not deep or all(self.con(a) in steady for a in inner)):
            return self.op(e["t"], {"list": "list.copy", "dict": "map.copy_linked", "set": "set.copy_hash"}[c], e)
        raise Refused(node, f"a copy of {show(e['t'])}")

    # ---- patterns

    def with_pattern(self, how, node):
        if how == "escape":
            return self.op(self.long_type(), "regex.quote", self.string(self.one(node)[0]))
        if how == "compile":
            return self.pattern(node.args[0], self.flags_of(node, 1))
        most = {"sub": 4, "split": 3}.get(how, 2)
        p = self.pattern(node.args[0], self.flags_of(node, most), how)
        rest = ast.copy_location(ast.Call(node.func, node.args[1:most], [k for k in node.keywords if k.arg != "flags"]), node)
        return getattr(self, f"pattern_{how}")(p, rest, False, node)

    def flags_of(self, node, at):
        """The letters of the flags that a call gives: `re.IGNORECASE | re.M`."""
        given = next((k.value for k in node.keywords if k.arg == "flags"), node.args[at] if len(node.args) > at else None)
        out = ""
        while given is not None:
            one, given = (given.right, given.left) if isinstance(given, ast.BinOp) and isinstance(given.op, ast.BitOr) else (given, None)
            letter = FLAGS.get((self.d.library(one) or "")[3:])
            if letter is None:
                raise Refused(one, f"the flag {ast.unparse(one)}")
            out = letter + out
        return out

    def pattern(self, node, flags="", how=""):
        """A pattern, with the texts that its groups find: those that need not take part can be `None`."""
        e = self.solid(self.expr(node))
        if self.con(e) == "pattern":
            return e
        if self.con(e) is None:
            return self.unknown(node)
        if self.con(e) != "str":
            raise Refused(node, f"{show(e['t'])} as a pattern")
        k = e["k"]
        if not (isinstance(k, dict) and "Str" in k):
            t = T("pattern")
            t.default = ()
            return self.op(t, "regex.new", self.long(e))
        text = k["Str"]
        try:
            tree = grammar.parse(text)
        except re.error as why:
            raise Refused(node, f"the pattern {text!r}: {why}")
        t = T("pattern", [self.long_type() if there else T("opt", [self.long_type()]) for there in taking_part(tree)])
        t.default = tuple(sorted((i, n) for n, i in tree.state.groupdict.items()))
        for op, arg in walk_pattern(tree):
            if str(op) in ("GROUPREF", "ASSERT", "ASSERT_NOT", "GROUPREF_EXISTS", "ATOMIC_GROUP"):
                raise Refused(node, f"the pattern {text!r}, which looks around or back")
        text = in_regex(text)
        one = len(tree) != 1 or str(tree[0][0]) != "BRANCH"
        if how == "fullmatch":
            text = f"^{text}$" if one else f"^(?:{text})$"
        elif how == "match" and not text.startswith("^"):
            text = f"^{text}" if one else f"^(?:{text})"
        return self.op(t, "regex.new", self.word((f"(?{flags})" if flags else "") + text))

    def captures(self, p):
        t = T("captures", self.types.find(p["t"]).args)
        t.default = self.types.find(p["t"]).default
        return t

    def pattern_search(self, p, node, effect, at=None):
        s, = self.one(node)
        if self.con(p) is None:
            return self.unknown(node)
        return self.op(T("opt", [self.captures(p)]), "regex.captures", p, self.string(s))

    def pattern_match(self, p, node, effect, at=None):
        """A match at the start of the text."""
        if at is None and self.con(p) is not None:
            p = self.op(p["t"], "regex.start", p)
        return self.pattern_search(p, node, effect)

    def pattern_fullmatch(self, p, node, effect, at=None):
        if at is None and self.con(p) is not None:
            p = self.op(p["t"], "regex.whole", p)
        return self.pattern_search(p, node, effect)

    def pattern_findall(self, p, node, effect, at=None):
        s = self.found_all(p, self.string(self.one(node)[0]), False, node)
        return self.collect(s, "into.list", self.new(node, "found", "list", [self.item(s)]), node)

    def found_all(self, p, s, places, node):
        """All that a pattern finds in a text: the places, or the texts that `findall` gives for them."""
        groups = self.types.find(p["t"]).args
        found = self.captures(p)
        p_ = f"found#f{self.number_of(node)}"
        if places or groups:
            out = self.op(T("stream", [found]), "regex.stream", p, s)
            if places:
                return out
            it = self.local(p_, found)
            parts = [self.group_text(it, i + 1, True) for i in range(len(groups))]
            item = self.new(node, "groups", "tuple", [x["t"] for x in parts]) if len(parts) > 1 else parts[0]["t"]
            made = self.op(item, "tuple.new", *parts) if len(parts) > 1 else parts[0]
        else:
            found = T("found")
            out = self.op(T("stream", [found]), "regex.stream_found", p, s)
            made = self.op(self.long_type(), "found.text", self.local(p_, found))
        return self.op(T("stream", [made["t"]]), "stream.map", out, self.function_core([(p_, found)], made))

    def pattern_finditer(self, p, node, effect, at=None):
        raise Refused(node, "finditer that is not walked at once")

    def pattern_split(self, p, node, effect, at=None):
        if self.types.find(p["t"]).args:
            raise Refused(node, "re.split by a pattern with groups")
        s, = self.one(node)
        t = self.new(node, "parts", "list", [self.long_type()])
        return self.op(t, "regex.split_limit", p, self.string(s), self.int(-1))

    def pattern_sub(self, p, node, effect, at=None):
        new, s, *n = [*self.one(node, 2, 3), *(k.value for k in node.keywords)]
        if n and not (isinstance(n[0], ast.Constant) and n[0].value == 1):
            raise Refused(node, "re.sub with a count other than 1")
        if isinstance(new, ast.Constant) and isinstance(new.value, str):
            new = self.word(template(new.value))
        elif isinstance(new, ast.Lambda) or isinstance(new, ast.Name) and self.con(self.expr(new)) == "fn":
            new = self.lambda_(new, [self.captures(p)])
        else:
            new = self.op(self.long_type(), "regex.as_it_is", self.string(new))
        return self.op(self.long_type(), "regex.replace_first" if n else "regex.replace_all", p, self.string(s), new)

    def group_text(self, m, which, always=False):
        """The text of a group; `always`: the empty text where the group has none."""
        i = which if isinstance(which, int) else next((i for i, n in self.types.find(m["t"]).default or () if n == which), None)
        groups = self.types.find(m["t"]).args
        if i is None or i > len(groups):
            raise Refused(ast.Pass(lineno=self.line), f"the group {which} of a pattern")
        place = self.int(which) if isinstance(which, int) else self.word(which)
        if i == 0 or self.con(groups[i - 1]) == "str":
            return self.op(self.long_type(), "match.text", m, place)
        e = self.op(groups[i - 1], "match.maybe", m, place)
        return self.op(self.long_type(), "or_else", e, self.str("")) if always else e

    def captures_group(self, m, node, effect):
        if any(not (isinstance(a, ast.Constant) and isinstance(a.value, (int, str))) for a in node.args):
            raise Refused(node, "a group whose number is computed")
        parts = [self.group_text(m, a.value) for a in node.args or [ast.Constant(0)]]
        return parts[0] if len(parts) == 1 else self.op(self.new(node, "groups", "tuple", [x["t"] for x in parts]), "tuple.new", *parts)

    def captures_groups(self, m, node, effect):
        other = self.one(node, 0, 1)
        m = self.held(m, node)
        parts = [self.group_text(m, i + 1) for i in range(len(self.types.find(m["t"]).args))]
        if other:
            parts = [self.op(self.long_type(), "or_else", x, self.string(other[0])) if self.con(x) == "opt" else x for x in parts]
        return self.op(self.new(node, "groups", "tuple", [x["t"] for x in parts]), "tuple.new", *parts)

    def _place(name):
        def how(self, m, node, effect):
            which = self.one(node, 0, 1)
            return self.op(INT, f"match.{name}", m, self.expr(which[0]) if which else self.int(0))
        return how

    captures_start, captures_end = _place("start"), _place("end")

    def captures_span(self, m, node, effect):
        m = self.held(m, node)
        ends = [self.captures_start(m, node, effect), self.captures_end(m, node, effect)]
        return self.op(self.new(node, "span", "tuple", [INT, INT]), "tuple.new", *ends)

    def with_two(self, f):
        """`operator.mul` or a function of the program as a function of two values that is written out."""
        library = self.d.library(f)
        if library not in SHORT:
            return f
        return self.made(f, "of two", lambda: ast.parse(f"lambda a, b: {SHORT[library].format('a', 'b')}", mode="eval").body)

    @staticmethod
    def endless_stream(s):
        """Whether the steps of the stream begin with one that has no end, and nothing ends it."""
        while isinstance(s["k"], dict) and "Op" in s["k"]:
            name, args = s["k"]["Op"]
            if name in ("stream.iterate", "stream.cycle", "stream.generate"):
                return True
            if name in ("stream.limit", "stream.take_while", "stream.collect") or not name.startswith("stream") or not args:
                return False
            s = args[0]
        return False

    # ---- files

    def b_open(self, node):
        """`open(..)` outside of a `with`: only what reads all of the file at once."""
        path, mode = self.opened(node)
        if mode != "r":
            raise Refused(node, "a file that is opened to write outside of a with")
        self.there(path, node)
        return self.core(T("file"), {"File": {"text": self.op(self.long_type(), "fs.read_text", path)}})

    def opened(self, node):
        """The path and the mode of a call of `open`."""
        args = {**dict(zip(("path", "mode"), node.args)), **{k.arg: k.value for k in node.keywords}}
        mode = args["mode"].value if "mode" in args and isinstance(args["mode"], ast.Constant) else "r" if "mode" not in args else ""
        mode = mode.replace("t", "") or "r"
        said = args.get("encoding")
        if mode not in ("r", "w", "a", "x") or said is not None and ast.unparse(said).strip("'").lower() not in ("utf-8", "utf8", "ascii") \
                or set(args) - {"path", "mode", "encoding", "newline"} or "path" not in args and "file" not in args:
            raise Refused(node, f"a file that is opened by {ast.unparse(node)}")
        return self.string(args.get("path")), mode

    def there(self, path, node):
        """What Python says where a file is missing, if the program can hear it."""
        if self.fixed or not self.d.catches & {"OSError", "IOError", "FileNotFoundError", "Exception"}:
            return
        message = self.concat([self.word("[Errno 2] No such file or directory: "), self.op(self.long_type(), "literal", self.long(path))])
        self.pre.append(self.stmt({"If": {"c": self.negate(self.op(BOOL, "fs.exists", path)),
                                          "t": [self.raising("FileNotFoundError", message)], "e": []}}))

    def entered(self, item, s):
        """What a `with` does before and after its body for one of its values, and whether the second is also done where
        the body ends in another way."""
        call, target = item.context_expr, item.optional_vars
        if not (isinstance(call, ast.Call) and isinstance(call.func, ast.Name) and call.func.id == "open"
                and self.is_builtin(call.func)) or not isinstance(target, ast.Name):
            raise Refused(s, f"a with of {ast.unparse(item.context_expr)}")
        path, mode = self.opened(call)
        web = getattr(target, "web", target.id)
        if mode == "r":
            self.there(path, call)
            uses = [n for b in s.body for n in names(b) if n.id == target.id]
            text = self.op(self.long_type(), "fs.read_text", path)
            if len(uses) == 1:
                self.scope[web] = lambda: self.core(T("file"), {"File": {"text": text}})
                return [], [], False
            name = f"text#w{self.number_of(s)}"
            lines, t = f"lines#w{self.number_of(s)}", T("lines")
            self.scope[web] = lambda: self.core(T("file"), {"File": {"lines": self.local(lines, t)}})
            return [self.stmt({"Let": {"name": name, "ty": self.long_type(), "init": text}}),
                    self.stmt({"Let": {"name": lines, "ty": t, "init": self.op(t, "lines.of", self.local(name, self.long_type()))}})], [], False
        path = self.held(path, call)
        name = f"text#w{self.number_of(s)}"
        out = self.local(name, self.long_type())
        self.scope[web] = lambda: self.core(T("file"), {"File": {"out": out}})
        end = self.op(NONE, "fs.append_text", path, out, self.bool(True)) if mode == "a" else self.op(NONE, "fs.write_text", path, out)
        if mode == "x":
            raise Refused(call, "a file that must not be there yet")
        leaves = any(isinstance(n, (ast.Return, ast.Break, ast.Continue)) for b in s.body for n in ast.walk(b))
        return [self.stmt({"Let": {"name": name, "ty": self.long_type(), "init": self.word("")}})], [self.stmt({"Expr": end})], leaves

    def lines_only(self, node):
        """Whether nobody asks for the end of a line that stands for `node`: `line.strip()`."""
        return id(node) in self.d.stripped

    def file_lines(self, e, node):
        """The lines of a file as a stream; those of `node` keep their ends if someone asks for them."""
        f = e["k"]["File"]
        t = T("stream", [self.new(node, "line", "str")])
        self.types.find(self.item({"t": t})).long = True
        if not self.lines_only(node):
            if "text" not in f:
                raise Refused(node, "lines with their ends; take the end off with rstrip")
            return self.op(t, "stream", self.op(T("list", [self.item({"t": t})]), "str.lines_whole", f["text"]))
        if "input" in f:
            return self.op(t, "input.read_lines")
        if "lines" in f:
            return self.op(t, "stream", self.op(T("list", [self.item({"t": t})]), "lines.rest", f["lines"]))
        return self.op(t, "stream", self.op(T("list", [self.item({"t": t})]), "str.lines", f["text"]))

    def file_read(self, e, node, effect):
        self.one(node, 0)
        f = e["k"]["File"]
        if "input" in f:
            return self.op(self.long_type(), "input.read_all")
        if "text" not in f:
            raise Refused(node, "a read of the rest of a file")
        return f["text"]

    def file_readlines(self, e, node, effect):
        s = self.file_lines(e, node)
        return self.collect(s, "into.list", self.new(node, "lines", "list", [self.item(s)]), node)

    def file_readline(self, e, node, effect):
        """The next line, or the empty text at the end."""
        if not self.lines_only(node):
            raise Refused(node, "a line with its end; take the end off with rstrip")
        f = e["k"]["File"]
        t = T("opt", [self.long_type()])
        if "out" in f:
            raise Refused(node, "a line of a file that is written")
        line = self.op(t, "input.read_line") if "input" in f else self.op(t, "lines.next", f["lines"]) if "lines" in f else \
            self.op(t, "stream.first", self.file_lines(e, node))
        return self.op(self.long_type(), "or_else", line, self.str(""))

    def file_write(self, e, node, effect):
        x, = self.one(node)
        return self.written(e, [self.string(x)], node)

    def written(self, e, parts, node):
        """Adds to the text that a file gets at the end of its `with`."""
        f = e["k"]["File"]
        if "out" not in f:
            raise Refused(node, "a write to a file that is read")
        return self.core(self.long_type(), {"Assign": {"target": f["out"], "value": self.concat([f["out"], *parts])}})

    def file_writelines(self, e, node, effect):
        s = self.iterate(self.one(node)[0])
        joined = self.op(self.long_type(), "stream.collect", s, self.op(
            T("collector", [self.item(s), self.long_type()]), "into.text", self.str("")))
        return self.written(e, [joined], node)

    def file_close(self, e, node, effect):
        return None

    file_flush = file_close

    def b_input(self, node):
        ask = self.one(node, 0, 1)
        if ask:
            self.pre.append(self.stmt({"Expr": self.op(NONE, "out.print", self.text(self.expr(ask[0]), node))}))
        self.libraries.add("EOFError")
        line = self.op(T("opt", [self.long_type()]), "input.read_line")
        return self.op(self.long_type(), "opt.need", line)

    # ---- texts laid out

    def str_format(self, e, node, effect):
        """`"{} of {}".format(a, b)`, as the f-string that says the same."""
        k = node.func.value
        if not (isinstance(k, ast.Constant) and isinstance(k.value, str)):
            raise Refused(node, "the format of a text that is not a constant")
        return self.expr(self.made(node, "format", lambda: self.from_format(k.value, node)))

    def from_format(self, text, node):
        given = {k.arg: k.value for k in node.keywords}
        count = [0]

        def value(name):
            first, rest = re.match(r"(\w*)(.*)", name).groups()
            if not first:
                first, count[0] = str(count[0]), count[0] + 1
            of = node.args[int(first)] if first.isdigit() and int(first) < len(node.args) else given.get(first)
            if of is None:
                raise Refused(node, f"a format of {text!r} with these arguments")
            if rest:
                rest = re.sub(r"\[([A-Za-z_]\w*)\]", r"['\1']", rest)
                path = ast.parse("it" + rest, mode="eval").body

                class Put(ast.NodeTransformer):
                    def visit_Name(self, n):
                        return of
                return Put().visit(path)
            return of

        def parts(text):
            out = []
            for plain, name, spec, how in string.Formatter().parse(text):
                if plain:
                    out.append(ast.Constant(plain))
                if name is not None:
                    of = value(name)
                    out.append(ast.FormattedValue(of, ord(how) if how else -1, ast.JoinedStr(parts(spec)) if spec else None))
            return out
        return ast.JoinedStr(parts(text))

    def percent(self, node):
        """`"%d of %s" % (a, b)`, as the f-string that says the same."""
        text, right = node.left.value, node.right
        if isinstance(right, ast.Tuple):
            return self.expr(self.made(node, "percent", lambda: self.from_percent(text, right.elts, node)))
        if isinstance(right, ast.Dict):
            named = {k.value: v for k, v in zip(right.keys, right.values) if isinstance(k, ast.Constant)}
            return self.expr(self.made(node, "percent", lambda: self.from_percent(text, named, node)))
        e = self.solid(self.expr(right))
        if self.con(e) is None:
            return self.unknown(node)
        if self.con(e) != "tuple":
            return self.expr(self.made(node, "percent", lambda: self.from_percent(text, [right], node)))
        e = self.held(e, node)
        n = len(self.types.find(e["t"]).args)
        for i in range(n):
            self.scope[f"part#{i}"] = lambda i=i: self.part(e, i)
        return self.expr(self.made(node, "percent", lambda: self.from_percent(
            text, [ast.Name(f"part#{i}", ast.Load()) for i in range(n)], node)))

    def from_percent(self, text, given, node):
        out, at, count = [], 0, 0
        for m in PERCENT.finditer(text):
            if "%" in text[at:m.start()]:
                break
            if m.start() > at:
                out.append(ast.Constant(text[at:m.start()]))
            at = m.end()
            kind, flags = m["kind"], m["flags"]
            if kind == "%":
                out.append(ast.Constant("%"))
                continue
            if m["width"] == "*" or "#" in flags or " " in flags or m["name"] and not isinstance(given, dict):
                raise Refused(node, f"the format {m[0]!r}")
            of = given.get(m["name"]) if isinstance(given, dict) else given[count] if count < len(given) else None
            count += 1
            if of is None:
                raise Refused(node, "not enough arguments for a format")
            words = kind in "rsac"
            spec = ("<" if "-" in flags else ">") + m["width"] if m["width"] and ("-" in flags or words) else m["width"] or ""
            if words:
                spec += f".{m['places']}" if m["places"] else ""
            else:
                spec = ("+" if "+" in flags else "") + ("0" if "0" in flags and "-" not in flags else "") + spec
                if spec.startswith("+") and "<" in spec:
                    spec = "<+" + spec[2:]
                spec += (f".{m['places']}" if m["places"] else "") + ("" if kind in "diu" else kind)
            made = ast.FormattedValue(of, {"r": 114, "s": 115}.get(kind, -1), ast.JoinedStr([ast.Constant(spec)]) if spec else None)
            made.whole = kind in "diu"
            out.append(made)
        if "%" in text[at:] or not isinstance(given, dict) and count != len(given):
            raise Refused(node, f"the format {text!r} with these arguments")
        if text[at:]:
            out.append(ast.Constant(text[at:]))
        return ast.JoinedStr(out)


def store(text):
    """The target that a text names."""
    return ast.parse(f"{text} = 0").body[0].targets[0]


def walk_pattern(tree):
    """The parts of a pattern that Python has read."""
    if isinstance(tree, grammar.SubPattern):
        for op, arg in tree:
            yield op, arg
            yield from walk_pattern(arg)
    elif isinstance(tree, (list, tuple)):
        for x in tree:
            yield from walk_pattern(x)


def taking_part(tree):
    """Of each group of a pattern, whether it has a text wherever the pattern matches."""
    always = set()

    def look(x, sure):
        if isinstance(x, grammar.SubPattern):
            for op, arg in x:
                kind = str(op)
                if kind == "SUBPATTERN":
                    if sure and arg[0] is not None:
                        always.add(arg[0])
                    look(arg[3], sure)
                elif kind in ("MAX_REPEAT", "MIN_REPEAT", "POSSESSIVE_REPEAT"):
                    look(arg[2], sure and arg[0] > 0)
                elif kind == "BRANCH":
                    for b in arg[1]:
                        look(b, False)
    look(tree, True)
    return [i in always for i in range(1, tree.state.groups)]


def in_regex(text):
    """A pattern of Python's as `regex` in Rust reads it."""
    out, inside, i = "", False, 0
    while i < len(text):
        c = text[i]
        if c == "\\":
            out += {"Z": "\\z"}.get(text[i + 1], text[i:i + 2])
            i += 2
            continue
        if inside and c == "[":
            out += "\\["
        else:
            out += c
        if c == "[" and not inside:
            inside = True
            if text[i + 1:i + 2] == "^":
                i += 1
                out += "^"
            if text[i + 1:i + 2] == "]":
                i += 1
                out += "\\]"
        elif c == "]":
            inside = False
        i += 1
    return out


def template(text):
    """What `re.sub` puts in for a match, as `regex` in Rust writes it."""
    text = text.replace("$", "$$")
    text = re.sub(r"\\g<(\w+)>|\\(\d)", lambda m: "${" + (m[1] or m[2]) + "}", text)
    return text.replace("\\n", "\n").replace("\\t", "\t").replace("\\\\", "\\")
