"""The whole program as Core: classes, constructors, constants and the statements it starts with."""
import ast
import json

from lower import Lowering
from program import EXCEPTIONS, MODULE, Function
from scopes import Refused, Scopes, reads, targets
from shapes import INT, NONE, PRIMS, T

# Which exception an operation raises that cannot do its work, and what it says. An operation can
# have an entry of its own; the others are those of the kind of failure.
FAILURES = {
    "Index": ("IndexError", "list index out of range"),
    "list.put": ("IndexError", "list assignment index out of range"),
    "list.take_at": ("IndexError", "pop index out of range"),
    "list.take_last": ("IndexError", "pop from empty list"),
    "deque.pop_front": ("IndexError", "pop from an empty deque"),
    "deque.pop_back": ("IndexError", "pop from an empty deque"),
    "str.at": ("IndexError", "string index out of range"),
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
}
# What `type(x).__name__` says of the plain values.
NAMES = {"Bool": "bool", "Char": "str", "I64": "int", "F64": "float", "Str": "str"}


def in_hex(tree, text):
    """The ints that the program writes in base 16, and never in base 10."""
    lines = text.encode().splitlines()
    written = {True: set(), False: set()}
    for n in ast.walk(tree):
        if isinstance(n, ast.Constant) and type(n.value) is int and n.value < 1 << 63:
            start = lines[n.lineno - 1][n.col_offset:][:2]
            written[start.lower() == b"0x"].add(n.value)
    return sorted(written[True] - written[False])


class Output(Lowering):
    def __init__(self, declared, file, text):
        super().__init__(declared, file)
        declared.ascii = text.isascii()

    def program(self, hex):
        d = self.d
        d.signatures()
        d.scopes()
        self.find_globals()
        for c in d.classes.values():
            if c.kind == "enum":
                c.fields["value"] = self.types.new((c.name, "value"))
        entry = self.start()
        while True:
            before = self.types.changes
            self.classes(entry)
            if self.types.changes == before:
                break
        self.last = True
        classes = self.classes(entry)
        needed = set()
        for name in {*self.libraries, "Exception", *(c for c, _ in FAILURES.values())}:
            needed |= {c.name for c in d.classes[name].lineage()}
        classes += [self.library_class(d.classes[n]) for n in EXCEPTIONS if n in needed]
        program = {
            "core": 1, "language": "python", "overflow": "Trap",
            "manner": {"texts": "Literal"},
            "entry": [MODULE, entry.core],
            "failures": {k: c for k, (c, _) in FAILURES.items()},
            "messages": {k: m for k, (_, m) in FAILURES.items()},
            "names": NAMES,
            "hex": hex,
            "classes": classes,
        }
        return json.dumps(self.plain(program), separators=(",", ":")) + "\n"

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
            return [self.plain(v) for v in x]
        return x

    def shown(self, t):
        t = self.types.find(t)
        c = t.con
        args = [self.shown(a) for a in t.args]
        if c in PRIMS:
            return PRIMS[c]
        if c in ("none", "void"):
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
        return {{"list": "List", "set": "Set", "deque": "Deque", "stream": "Stream"}[c]: args[0]}

    # ---- what the program starts with

    def find_globals(self):
        """The names of the module that its functions use become constants, or variables of it."""
        d = self.d
        used = set()
        for f in d.all():
            for s in f.node.body:
                used |= reads(s) - f.scopes.local
            used |= f.shared
        for c in d.classes.values():
            for _, v in c.statics.values():
                used |= reads(v)
        used &= d.module_names
        self.constants = []
        rest = []
        leading = True
        for s in d.body:
            names = set(targets(s.targets[0])) if isinstance(s, ast.Assign) else \
                set(targets(s.target)) if isinstance(s, ast.AnnAssign) else set()
            if names & used and len(names) == 1 and s.value is not None:
                name, = names
                if name in d.globals:
                    rest.append(s)
                    continue
                if not leading or not self.steady_value(s.value):
                    raise Refused(s, f"{name}, which functions use and the program computes as it runs")
                t = self.types.new(("global", name))
                d.globals[name] = t
                self.constants.append((name, t, s))
            else:
                rest.append(s)
                leading = leading and self.quiet(s)
        for name in sorted(used - set(d.globals)):
            raise Refused(d.body[0], f"{name}, which functions use and the program sets in a way that is not plain")
        d.body = rest

    def quiet(self, s):
        """Whether none of the program's functions run in the statement."""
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
        node = ast.parse("def main(): pass").body[0]
        node.body = body or [ast.Pass(lineno=1)]
        node.lineno = node.body[0].lineno
        f = Function(node, None, "static")
        f.name = "__main__" if main else "main"
        f.ret = NONE
        f.shared = set()
        f.scopes = Scopes(node.body, [], set(d.globals))
        d.functions[f.name] = f
        return f

    # ---- classes and functions

    def classes(self, entry):
        d = self.d
        statics = [self.static_field(n, t, s.value, s) for n, t, s in self.constants]
        functions = [self.method(f, entry) for f in d.functions.values()]
        out = [self.class_core(c) for c in d.classes.values() if c.node is not None]
        module = self.class_shell(MODULE, "Class", [])
        module.update(fields=statics, methods=functions)
        return [*out, module]

    def class_shell(self, name, kind, supers):
        return {"name": name, "short": name, "kind": kind, "params": [], "abstract": False, "supers": supers, "fields": [],
                "constants": [], "methods": [], "static_code": [], "file": self.file.name}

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

    def static_field(self, name, t, value, node):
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

    def method(self, f, entry=None):
        node = f.node
        self.enter(f)
        self.line = node.lineno
        params = []
        if f.kind == "instance":
            t = self.class_type(f.cls)
            self.this = lambda t=t: self.core(t, "This")
            self.scope[node.args.args[0].arg] = self.this
        for p, t in f.params:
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
                    raise Refused(node, f"{f.name}, which can end without a value")
                body.append(self.stmt({"Return": self.core(f.ret, "Null")}))
        name = f.core
        short = "main" if entry is f else "run" if f.name == "main" and f.cls is None else name.split("/")[0]
        return {"name": name, "short": short, "kind": "Ctor" if ctor else "Instance" if f.kind == "instance" else "Static",
                "params": params, "ret": self.class_type(f.cls) if ctor else f.ret, "body": body, "tparams": [],
                "line": node.lineno}

    def ends(self, body):
        """Whether nothing gets to the end of the statements."""
        if not body:
            return False
        s = body[-1]
        left = isinstance(s, (ast.While, ast.For)) and any(isinstance(n, ast.Break) for b in s.body for n in ast.walk(b))
        if isinstance(s, (ast.Return, ast.Raise)):
            return True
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
        if kind == "Class" and c.data is not None and c.data["eq"] and not c.method("__eq__"):
            kind = "Record"
        out = self.class_shell(c.core, kind, [self.class_type(c.base)] if c.base else [])
        out["abstract"] = c.abstract
        if c.kind == "enum":
            self.enum_core(c, out)
        out["fields"] += [{"name": n, "ty": t, "static": False, "final": False, "init": None, "line": c.node.lineno}
                          for n, t in c.fields.items()]
        out["fields"] += [self.static_field(n, t, v, v) for n, (t, v) in c.statics.items()]
        texts = {m for k in c.lineage() for m in k.methods}
        for m in c.methods.values():
            if m.name == "__post_init__":
                continue
            core = self.method(m)
            if m.name == "__repr__" and "__str__" in texts:
                core["name"], core["short"] = "literal/0", "literal"
            out["methods"].append(core)
        if c.data is not None:
            self.data_core(c, out, texts)
        elif c.kind != "enum" and "__init__" not in c.methods:
            self.plain_constructors(c, out)
        return out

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
        body += [self.assign(self.field(this, c, n), self.local(n, a)) for n, a in c.fields.items() if n in c.defaults]
        after = c.methods.get("__post_init__")
        if after:
            self.enter(after)
            self.this = lambda: this
            self.scope[after.node.args.args[0].arg] = self.this
            body += self.block(after.node.body)
            self.enter_plain(c)
        out["methods"].append(self.constructor_core(c, params, body))
        if c.data["repr"] and "__repr__" not in c.methods:
            parts = []
            for i, (n, _) in enumerate(params):
                parts += [self.str(f"{', ' if i else f'{c.name}('}{n}="), self.literal(self.field(this, c.field(n), n), c.node)]
            e = self.concat([*parts, self.str(")")])
            out["methods"].append(self.method_core(c, "literal" if "__str__" in texts else "toString", [], e["t"],
                                                   [self.stmt({"Return": e})]))
        if c.data["order"]:
            other = self.local("other", t)
            pairs = [(self.field(this, c.field(n), n), self.field(other, c.field(n), n)) for n, _ in params]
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
            texts.append(("literal", [self.str(f"<{c.name}."), name, self.str(": "),
                                      self.literal(self.field(this, c, "value"), c.node), self.str(">")]))
        if "__str__" not in c.methods:
            texts.append(("toString", [self.str(f"{c.name}."), name]))
        for n, parts in texts:
            e = self.concat(parts)
            out["methods"].append(self.method_core(c, n, [], e["t"], [self.stmt({"Return": e})]))
        if ("enums", c.name) in self.extra:
            p = self.local("value", value)
            body = [self.stmt({"If": {"c": self.compare(ast.Eq(), p, k["args"][0], c.node), "t": [self.stmt(
                {"Return": self.core(t, {"Enum": {"class": c.core, "name": k["name"]}})})], "e": []}}) for k in out["constants"]]
            body.append(self.raising("ValueError", self.concat([self.literal(p, c.node), self.str(f" is not a valid {c.name}")])))
            out["methods"].append(self.method_core(c, "of", [("value", value)], t, body, "Static"))
