"""The whole program as Core: classes, constructors, constants and the statements it starts with."""
import ast
import json

from heaps import Heaps
from lower import Lowering
from program import EXCEPTIONS, MODULE, Function, short
from scopes import Refused, Scopes, inside, names, reads, targets
from shapes import BOOL, INT, NONE, PRIMS, Again, T

# Which exception an operation raises that cannot do its work, and what it says. An operation can
# have an entry of its own; the others are those of the kind of failure.
FAILURES = {
    "Index": ("IndexError", "list index out of range"),
    "list.put": ("IndexError", "list assignment index out of range"),
    "list.take_at": ("IndexError", "pop index out of range"),
    "list.take_last": ("IndexError", "pop from empty list"),
    "deque.pop_front": ("IndexError", "pop from an empty deque"),
    "deque.pop_back": ("IndexError", "pop from an empty deque"),
    "deque.first": ("IndexError", "list index out of range"),
    "list.heap_pop": ("IndexError", "index out of range"),
    "str.at": ("IndexError", "string index out of range"),
    "sys.arg": ("IndexError", "list index out of range"),
    "Key": ("KeyError", "{}"),
    "list.place_of": ("ValueError", "{} is not in list"),
    "str.place_of": ("ValueError", "substring not found"),
    "list.take_out": ("ValueError", "list.remove(x): x not in list"),
    "int.parse": ("ValueError", "invalid literal for int() with base 10: {}"),
    "float.parse": ("ValueError", "could not convert string to float: {}"),
    "int.quotient": ("ZeroDivisionError", "division by zero"),
    "float.quotient": ("ZeroDivisionError", "float division by zero"),
    "math.floor_div": ("ZeroDivisionError", "integer division or modulo by zero"),
    "math.floor_mod": ("ZeroDivisionError", "integer modulo by zero"),
    "or_empty": ("ValueError", "{}"),
    "float.in_domain": ("ValueError", "math domain error"),
    "Io": ("OSError", None),
    "opt.need": ("EOFError", "EOF when reading a line"),
    "opt.get": ("StopIteration", ""),
}
LIBRARY = {"pattern": "Pattern", "captures": "Captures", "found": "Found", "lines": "Lines", "args": "Args"}
# What `type(x).__name__` says of the plain values.
NAMES = {"Bool": "bool", "Char": "str", "I64": "int", "F64": "float", "Str": "str"}


def in_hex(tree):
    """The ints that the program writes in base 16, and never in base 10."""
    lines = {}
    written = {True: set(), False: set()}
    for n in ast.walk(tree):
        if isinstance(n, ast.Constant) and type(n.value) is int and n.value < 1 << 63 and hasattr(n, "source"):
            if n.source not in lines:
                lines[n.source] = n.source.read_bytes().splitlines()
            start = lines[n.source][n.lineno - 1][n.col_offset:][:2]
            written[start.lower() == b"0x"].add(n.value)
    return sorted(written[True] - written[False])


class Output(Lowering):
    def __init__(self, declared, file, text):
        super().__init__(declared, file)

    def program(self, hex):
        d = self.d
        d.scopes()
        self.find_globals()
        for c in d.classes.values():
            if c.kind == "enum":
                c.fields["value"] = self.types.new((c.name, "value"))
        self.entry = self.start()
        while True:
            before = self.types.changes, len(self.reached)
            self.classes()
            if (self.types.changes, len(self.reached)) == before:
                break
        self.join_copies()
        self.last = True
        classes = self.classes()
        messages = {k: m for k, (_, m) in FAILURES.items() if m is not None}
        # A queue without elements says what one of the two kinds of queues says.
        deques = any(m == "collections" for m, _ in d.imports.values())
        seen = not d.catches.isdisjoint(("IndexError", "LookupError", "Exception"))
        if not (deques and seen) and Heaps(self.types).turn(classes):
            messages["deque.pop_front"] = messages["list.heap_pop"]
        needed = set()
        for name in {*self.libraries, "Exception", *(c for c, _ in FAILURES.values())}:
            needed |= {c.name for c in d.classes[name].lineage()}
        classes += [self.library_class(d.classes[n]) for n in EXCEPTIONS if n in needed]
        program = {
            "core": 1, "language": "python", "overflow": "Trap",
            "manner": {"texts": "Literal"},
            "entry": [MODULE, self.entry.core],
            "failures": {k: c for k, (c, _) in FAILURES.items()},
            "messages": messages,
            "names": NAMES,
            "hex": hex,
            "command": self.command_core(),
            "classes": classes,
        }
        return json.dumps(self.plain(program), separators=(",", ":")) + "\n"

    def join_copies(self):
        """Readings of a function that came to the same types are one function."""
        found, count = {}, {}
        for f in self.reached:
            of = getattr(f, "of", None) or f
            types = json.dumps([self.plain(t) for _, t in [*f.everything, ("", f.ret)]])
            outer = f.outer and f.outer.number
            first = found.setdefault((id(f.node), outer, types), f)
            if first is not f:
                f.same = first
            elif of is not f:
                f.number = count[id(of)] = count.get(id(of), -1) + 1

    def plain(self, x):
        """Core with its types written out."""
        if isinstance(x, T):
            return self.shown(x)
        if isinstance(x, dict):
            out = {k: self.plain(v) for k, v in x.items()}
            if out.get("t") == "Char" and isinstance(out["k"], dict) and "Str" in out["k"]:
                out["k"] = {"Char": ord(out["k"]["Str"])}
            return out
        if isinstance(x, (list, tuple)):
            return [self.plain(v) for v in x if not self.known_place(v)]
        return x

    def known_place(self, x):
        """Whether it is a parameter, a local, a field or a value for one that only says where the program
        writes to: that is known where it writes."""
        if not isinstance(x, dict):
            return False
        k = x.get("k") if "l" in x and "t" not in x else None
        if isinstance(k, dict):
            x = k.get("Let") or k.get("Expr") or {}
        t = x.get("ty") or x.get("t")
        return isinstance(t, T) and self.types.con(t) in ("out", "err", "parser")

    def shown(self, t):
        t = self.types.find(t)
        c = t.con
        args = [self.shown(a) for a in t.args]
        if c in PRIMS:
            return PRIMS[c]
        if c in ("none", "void", "parser"):
            return "Void"
        if c is None or c == "never":
            return "Any"
        if c == "str":
            return "Char" if self.types.is_char(t) else "Str"
        if c.startswith("class:"):
            return {"Class": [self.d.classes[c[6:]].core, []]}
        if c == "opt":
            return {"Boxed": args[0]} if args[0] in ("I64", "F64", "Bool", "Char") else args[0]
        if c == "dict":
            return {"Map": args}
        if c == "tuple":
            return {"Tuple": args}
        if c == "fn":
            return {"Fn": [args[:-1], args[-1]]}
        if c == "collector":
            return {"Collector": args}
        if c in LIBRARY:
            return {"Lib": LIBRARY[c]}
        if c in ("out", "err"):
            return c
        return {{"list": "List", "set": "Set", "deque": "Deque", "stream": "Stream"}[c]: args[0]}

    # ---- what the program starts with

    def find_globals(self):
        """The names of the module that its functions use become constants, or variables of it."""
        d = self.d
        used = set()
        for f in d.all():
            used |= {n.id for n in names(f.node)}
            used |= {x for n in ast.walk(f.node) if isinstance(n, ast.Global) for x in n.names}
        for c in d.classes.values():
            for _, v in c.statics.values():
                used |= reads(v)
        used &= d.module_names
        self.constants = []
        rest = []
        leading = True
        for s in d.body:
            given = set(targets(s.targets[0])) if isinstance(s, ast.Assign) else \
                set(targets(s.target)) if isinstance(s, ast.AnnAssign) else set()
            if given & used and len(given) == 1 and s.value is not None:
                name, = given
                if name in d.globals:
                    rest.append(s)
                    continue
                t = self.types.new(("global", name))
                d.globals[name] = t
                if leading and self.steady_value(s.value):
                    self.constants.append((name, t, s))
                else:
                    # It has a value from where the program computes it on.
                    self.constants.append((name, t, None))
                    rest.append(s)
                    leading = leading and self.quiet(s)
            else:
                rest.append(s)
                leading = leading and self.quiet(s)
        for name in sorted(used - set(d.globals)):
            t = self.types.new(("global", name))
            d.globals[name] = t
            self.constants.append((name, t, None))
        d.body = rest

    def quiet(self, s):
        """Whether none of the program's functions run in the statement."""
        if isinstance(s, (ast.Pass, ast.Import, ast.ImportFrom, ast.FunctionDef, ast.ClassDef)):
            return True
        return isinstance(s, (ast.Assign, ast.AnnAssign)) and (s.value is None or self.steady_value(s.value))

    def steady_value(self, e):
        """Whether it is the same whenever it is computed, and nothing sees when."""
        for n in ast.walk(e):
            if isinstance(n, ast.Call):
                name = n.func.id if isinstance(n.func, ast.Name) and n.func.id not in self.d.imports else \
                    self.d.library(n.func)
                if name not in ("len", "range", "set", "list", "dict", "sorted", "sum", "min", "max", "abs",
                                "collections.defaultdict", "collections.deque", "math.sqrt"):
                    return False
        return True

    def start(self):
        """The function that runs the module's own statements."""
        d = self.d
        body = []
        for s in d.body:
            test = isinstance(s, ast.If) and ast.unparse(s.test) == "__name__ == '__main__'" and not s.orelse
            body += s.body if test else [s]
        main = d.functions.get("main")
        if len(body) == 1 and ast.unparse(body[0]) == "main()" and main and not main.params:
            return main
        if not hasattr(d.tree, "main"):
            node = d.tree.main = ast.parse("def main(): pass").body[0]
            node.body = body or [ast.Pass(lineno=1)]
            node.lineno = node.body[0].lineno
            node.scopes = Scopes(node.body, [], set(d.globals))
        f = Function(d.tree.main, None, "static")
        f.name = "__main__" if main else "main"
        f.ret = NONE
        f.shared = set()
        f.scopes = f.node.scopes
        d.functions[f.name] = f
        return f

    # ---- classes and functions

    def classes(self):
        """All that runs as Core: what the program starts with, and what that calls."""
        d = self.d
        self.reached, self.known = [], set()
        self.reach(self.entry)
        out = [self.class_core(c) for c in d.classes.values() if c.node is not None]
        methods = {}
        for f in self.reached:
            # It grows while this goes through it.
            methods.setdefault(f.owner, []).append((f, self.method(f)))
        for c, made in zip([c for c in d.classes.values() if c.node is not None], out):
            texts = {m for k in c.lineage() for m in k.methods}
            for f, core in methods.get(c.core, []):
                if f.name == "__repr__" and "__str__" in texts:
                    core["name"], core["short"] = "literal/0", "literal"
                made["methods"].append(core)
        statics, i = {}, 0
        while i < len(self.constants):
            n, t, s = self.constants[i]
            home = self.home(n)
            statics.setdefault(home["class"], []).append(self.static_field(home["name"], t, s and s.value, s))
            i += 1
        own = {c.core for c in d.classes.values()}
        for name in sorted({*statics, *methods, MODULE} - own, key=lambda n: (n == MODULE, n)):
            out.append({**self.class_shell(name, "Class", []), "fields": statics.get(name, []),
                        "methods": [m for _, m in methods.get(name, [])]})
        return out

    def class_shell(self, name, kind, supers):
        return {"name": name, "short": short(name), "kind": kind, "params": [], "abstract": False, "supers": supers, "fields": [],
                "constants": [], "methods": [], "static_code": [], "file": self.d.files.get(name, self.file.name)}

    def library_class(self, c):
        out = self.class_shell(c.core, "Exception", [{"Class": [c.base.core, []]}] if c.base else [])
        out["file"] = ""
        return out

    def enter(self, f):
        self.function = f
        self.scope = {}
        self.pre = []
        self.narrowed = {}
        self.temps = 0
        self.caught = []
        self.escape = None
        self.fixed = 0
        for s in getattr(f.node, "body", []):
            self.declare_all(s)

    def static_field(self, name, t, value, node):
        if value is None:
            return {"name": name, "ty": t, "static": True, "final": False, "init": None, "line": 0}
        f = Function(ast.parse("def x(): pass").body[0], None, "static")
        f.scopes = Scopes([], [], set())
        self.enter(f)
        self.at(node)
        if isinstance(node, ast.AnnAssign):
            self.types.unify(t, self.d.annotation(node.annotation, ("said", name, id(node))), node)
        e = self.again(self.expr_for(value, t, node), t)
        if self.pre:
            raise Refused(node, f"the value of {name}")
        return {"name": name, "ty": t, "static": True, "final": False, "init": e, "line": node.lineno}

    def declare_all(self, s):
        """The functions inside of this one are known from its start: they can call one another."""
        for n in inside([s]):
            if isinstance(n, ast.FunctionDef):
                self.declare_inner(n)

    def method(self, f):
        entry = self.entry
        node = f.node
        self.enter(f)
        self.line = node.lineno
        params = []
        if f.kind == "instance":
            t = self.class_type(f.cls)
            self.this = lambda t=t: self.core(t, "This")
            self.scope[node.args.args[0].arg] = self.this
        for p, t in f.everything:
            self.scope[p] = lambda p=p, t=t: self.local(p, t)
            params.append({"name": p, "ty": t})
        ctor = f.name == "__init__"
        if f.abstract:
            body = None
        elif ctor:
            body = self.constructor(f)
        else:
            body = self.block(node.body)
            if self.con(f.ret) not in ("none", None) and not self.ends(node.body):
                if self.con(f.ret) != "opt":
                    if f.node.returns is not None or f.ret.key is None:
                        raise Refused(node, f"{f.name}, which can end without a value")
                    self.types.optional.add(f.ret.key)
                    raise Again()
                body.append(self.stmt({"Return": self.core(f.ret, "Null")}))
        name = f.core
        short = "main" if entry is f else "run" if f.name == "main" and f.cls is None and not f.outer else name.split("/")[0]
        return {"name": name, "short": short, "kind": "Ctor" if ctor else "Instance" if f.kind == "instance" else "Static",
                "params": params, "ret": self.class_type(f.cls) if ctor else f.ret, "body": body, "tparams": [],
                "line": node.lineno}

    def ends(self, body):
        """Whether nothing gets to the end of the statements."""
        if not body:
            return False
        s = body[-1]
        left = isinstance(s, (ast.While, ast.For)) and any(isinstance(n, ast.Break) for b in s.body for n in ast.walk(b))
        if isinstance(s, (ast.Return, ast.Raise)) or isinstance(s, ast.Expr) and isinstance(s.value, ast.Call) \
                and self.d.library(s.value.func) == "sys.exit":
            return True
        if isinstance(s, ast.With):
            return self.ends(s.body)
        if isinstance(s, ast.If):
            return self.ends(s.body) and self.ends(s.orelse)
        if isinstance(s, ast.While):
            return isinstance(s.test, ast.Constant) and bool(s.test.value) and not left
        if isinstance(s, ast.For):
            return self.ends(s.orelse) and not left
        if isinstance(s, ast.Try):
            return self.ends(s.finalbody) or self.ends(s.orelse or s.body) and all(self.ends(h.body) for h in s.handlers)
        return False

    def constructor(self, f):
        """The body of `__init__`: that of the class above it runs first."""
        c = f.cls
        body = list(f.node.body)
        while body and isinstance(body[0], ast.Expr) and isinstance(body[0].value, ast.Constant):
            body.pop(0)
        first = self.stmt("Fields")
        if c.base is not None:
            at = next((i for i, s in enumerate(body) if self.is_super(s)), None)
            if at is None and not any(k.method("__init__") or k.data for k in c.base.lineage()) and not c.base.builtin:
                return [self.construct_core(c.base, "<init>/0", []), *self.block(body)]
            if at is None:
                raise Refused(f.node, f"a constructor of {c.name} that does not call super().__init__")
            if not all(self.early(s, f) for s in body[:at]):
                raise Refused(body[at], "super().__init__ after statements that could change what it does")
            first = self.construct_above(c, body.pop(at).value, f)
        return [first, *self.block(body)]

    @staticmethod
    def is_super(s):
        return isinstance(s, ast.Expr) and isinstance(s.value, ast.Call) and isinstance(s.value.func, ast.Attribute) \
            and s.value.func.attr == "__init__" and ast.unparse(s.value.func.value) == "super()"

    @staticmethod
    def early(s, f):
        """`self.x = x` can as well come after the constructor of the class above."""
        this = f.node.args.args[0].arg
        return isinstance(s, (ast.Assign, ast.AnnAssign)) and isinstance(s.value, (ast.Name, ast.Constant)) \
            and all(isinstance(t, ast.Attribute) and isinstance(t.value, ast.Name) and t.value.id == this
                    for t in (s.targets if isinstance(s, ast.Assign) else [s.target]))

    def construct_above(self, c, call, f):
        self.at(call)
        base, above = c.base, c.base.method("__init__")
        if base.exception and above is None:
            if len(call.args) > 1 or call.keywords:
                raise Refused(call, "an exception with several arguments")
            return self.exception_above(base, [self.exception_text(base, a) for a in call.args])
        if base.data is not None:
            params, defaults = self.data_fields(base)
        else:
            params, defaults = (above.params, above.defaults) if above else ([], {})
        if above:
            self.reach(above)
        args = self.arguments(call, params, defaults, "super().__init__")
        return self.construct_core(base, f"<init>/{len(params)}", args)

    def exception_above(self, base, args):
        if base.builtin:
            self.libraries.add(base.name)
            return self.construct_core(base, "library", args)
        self.extra.setdefault(("ctors", base.name), set()).add(len(args))
        return self.construct_core(base, f"<init>/{len(args)}", args)

    def construct_core(self, base, ctor, args):
        return self.stmt({"Construct": {"on": self.class_type(base), "ctor": ctor, "args": args}})

    def class_core(self, c):
        self.line = c.node.lineno
        kind = {"exception": "Exception", "enum": "Enum"}.get(c.kind, "Class")
        if kind == "Class" and c.data is not None and c.data["eq"] and not c.method("__eq__") and not self.by_some(c):
            kind = "Record"
        out = self.class_shell(c.core, kind, [self.class_type(c.base)] if c.base else [])
        out["abstract"] = c.abstract
        if c.kind == "enum":
            self.enum_core(c, out)
        out["fields"] += [{"name": n, "ty": t, "static": False, "final": False, "line": c.node.lineno,
                           "init": self.static_field(n, t, c.initial[n], c.initial[n])["init"] if n in c.initial else None}
                          for n, t in c.fields.items()]
        out["fields"] += [self.static_field(n, t, v, v) for n, (t, v) in c.statics.items()]
        texts = {m for k in c.lineage() for m in k.methods}
        for n in sorted(set(c.statics) & c.varied & self.extra.get("varied", set())):
            self.enter_plain(c)
            t = c.statics[n][0]
            value = self.core(t, {"Static": {"class": c.core, "name": n}})
            out["methods"].append(self.method_core(c, n, [], t, [self.stmt({"Return": value})]))
        if c.data is not None:
            self.data_core(c, out, texts)
        elif c.kind != "enum" and "__init__" not in c.methods:
            self.plain_constructors(c, out)
        return out

    def by_some(self, c):
        """Whether a dataclass compares its objects by some of its fields only."""
        return c.data["eq"] and len(self.all_fields(c, "compare")) < len(self.all_fields(c, "any"))

    def method_core(self, c, name, params, ret, body, kind="Instance"):
        return {"name": f"{name}/{len(params)}", "short": name, "kind": kind,
                "params": [{"name": p, "ty": t} for p, t in params], "ret": ret, "body": body, "tparams": [],
                "line": c.node.lineno}

    def constructor_core(self, c, params, body):
        return self.method_core(c, "<init>", params, self.class_type(c), body, "Ctor")

    def plain_constructors(self, c, out):
        """The constructors of a class that writes none."""
        self.line = c.node.lineno
        above = c.base.method("__init__") if c.base else None
        if c.exception and above is None:
            t = self.types.new(("message", c.name), "str")
            self.types.find(t).long = True
            for n in sorted(self.extra.get(("ctors", c.name), {1})):
                args = [self.local("message", t)][:n]
                out["methods"].append(self.constructor_core(c, [("message", t)][:n], [self.exception_above(c.base, args)]))
            return
        params = above.params if above else []
        if above:
            self.reach(above)
        first = self.stmt("Fields") if c.base is None else self.construct_core(
            c.base, f"<init>/{len(params)}", [self.local(p, t) for p, t in params])
        out["methods"].append(self.constructor_core(c, params, [first]))

    # ---- dataclasses and enums

    def data_core(self, c, out, texts):
        if "__init__" in c.methods:
            raise Refused(c.methods["__init__"].node, "a constructor in a dataclass")
        self.enter_plain(c)
        t = self.class_type(c)
        this = self.core(t, "This")
        params, _ = self.data_fields(c)
        if c.base is not None:
            above, _ = self.data_fields(c.base)
            body = [self.construct_core(c.base, f"<init>/{len(above)}", [self.local(p, a) for p, a in above])]
        else:
            body = [self.stmt("Fields")]
        given = {n for n, _ in params}
        for n, a in c.fields.items():
            if n in given:
                body.append(self.assign(self.field(this, c, n), self.local(n, a)))
            elif n in c.defaults and self.has_value(c.defaults[n]):
                body.append(self.assign(self.field(this, c, n), self.default(c.defaults[n], a, c.node)))
        after = c.methods.get("__post_init__")
        if after:
            self.enter(self.d.ready(after))
            self.this = lambda: this
            self.scope[after.node.args.args[0].arg] = self.this
            body += self.block(after.node.body)
            self.enter_plain(c)
        out["methods"].append(self.constructor_core(c, params, body))
        if c.data["repr"] and "__repr__" not in c.methods:
            parts = []
            for i, (n, _) in enumerate(self.all_fields(c, "repr")):
                parts += [self.str(f"{', ' if i else f'{c.short}('}{n}="), self.literal(self.field(this, c.field(n), n), c.node)]
            e = self.concat([*parts, self.str(")")])
            out["methods"].append(self.method_core(c, "literal" if "__str__" in texts else "toString", [], e["t"],
                                                   [self.stmt({"Return": e})]))
        other = self.local("other", t)
        pairs = [(self.field(this, c.field(n), n), self.field(other, c.field(n), n)) for n, _ in self.all_fields(c, "compare")]
        if self.by_some(c) and "__eq__" not in c.methods:
            same = None
            for a, b in pairs:
                one = self.compare(ast.Eq(), a, b, c.node)
                same = one if same is None else self.logic(True, same, one)
            out["methods"].append(self.method_core(c, "equals", [("other", t)], BOOL, [self.stmt({"Return": same or self.bool(True)})]))
        if c.data["order"]:
            out["methods"].append(self.method_core(c, "compareTo", [("other", t)], INT, self.chained(pairs)))

    def chained(self, pairs):
        """The order of the first pair that differs."""
        out = []
        for i, (a, b) in enumerate(pairs):
            one = self.op(INT, "compare", a, b)
            give = self.stmt({"Return": one})
            out.append(give if i + 1 == len(pairs) else self.stmt(
                {"If": {"c": self.binary("Ne", one, self.int(0)), "t": [give], "e": []}}))
        return out

    def enter_plain(self, c):
        f = Function(ast.parse("def x(self): pass").body[0], c, "instance")
        f.scopes = Scopes([], [], set())
        self.enter(f)
        self.line = c.node.lineno

    def enum_core(self, c, out):
        self.enter_plain(c)
        t = self.class_type(c)
        this = self.core(t, "This")
        value = c.fields["value"]
        automatic, seen = 0, []
        for name, v in c.members:
            self.line = v.lineno
            if isinstance(v, ast.Call) and self.d.library(v.func) == "enum.auto":
                e = self.int(automatic + 1)
            else:
                e = self.expr(v)
            if isinstance(e["k"], dict) and "Int" in e["k"]:
                automatic = e["k"]["Int"]
            if (k := json.dumps(self.plain(e["k"]))) in seen:
                raise Refused(v, "two members of an enum with the same value")
            seen.append(k)
            out["constants"].append({"name": name, "class": None, "ctor": "<init>/1", "args": [self.to(e, value, v)]})
        for k in out["constants"]:
            k["args"] = [self.again(a, value) for a in k["args"]]
        self.line = c.node.lineno
        body = [self.stmt("Fields"), self.assign(self.field(this, c, "value"), self.local("value", value))]
        out["methods"].append(self.constructor_core(c, [("value", value)], body))
        name = self.op(self.long_type(), "enum.name", this)
        texts = []
        if "__repr__" not in c.methods:
            texts.append(("literal", [self.str(f"<{c.short}."), name, self.str(": "),
                                      self.literal(self.field(this, c, "value"), c.node), self.str(">")]))
        if "__str__" not in c.methods:
            texts.append(("toString", [self.str(f"{c.short}."), name]))
        for n, parts in texts:
            e = self.concat(parts)
            out["methods"].append(self.method_core(c, n, [], e["t"], [self.stmt({"Return": e})]))
        if ("enums", c.name) in self.extra:
            p = self.local("value", value)
            body = [self.stmt({"If": {"c": self.compare(ast.Eq(), p, k["args"][0], c.node), "t": [self.stmt(
                {"Return": self.core(t, {"Enum": {"class": c.core, "name": k["name"]}})})], "e": []}}) for k in out["constants"]]
            body.append(self.raising("ValueError", self.concat([self.literal(p, c.node), self.str(f" is not a valid {c.short}")])))
            out["methods"].append(self.method_core(c, "of", [("value", value)], t, body, "Static"))
