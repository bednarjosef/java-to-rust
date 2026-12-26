"""Writes the functions of a Python program as Core, and finds the types while it does.

Every function is read again and again until no type changes; what the last reading gives is the
program. An expression of Core is a dict with its type (a node of `shapes`), line and kind.
"""
import ast
import contextlib

from calls import HINTED, Calls
from program import MODULE, Function
from scopes import COMPREHENSIONS, Refused, names, parameters, reads, targets
from shapes import BOOL, FLOAT, INT, NONE, PRIMS, Again, Mismatch, T, show

ARITHMETIC = {ast.Add: "Add", ast.Sub: "Sub", ast.Mult: "Mul", ast.BitAnd: "And", ast.BitOr: "Or", ast.BitXor: "Xor"}
COMPARE = {ast.Lt: "Lt", ast.LtE: "Le", ast.Gt: "Gt", ast.GtE: "Ge", ast.Eq: "Eq", ast.NotEq: "Ne"}
MIRROR = {"Lt": "Gt", "Le": "Ge", "Gt": "Lt", "Ge": "Le", "Eq": "Eq", "Ne": "Ne"}
OPPOSITE = {"Lt": "Ge", "Ge": "Lt", "Gt": "Le", "Le": "Gt"}
OPERATORS = {ast.Add: "__add__", ast.Sub: "__sub__", ast.Mult: "__mul__", ast.Div: "__truediv__",
             ast.FloorDiv: "__floordiv__", ast.Mod: "__mod__", ast.Pow: "__pow__", ast.MatMult: "__matmul__",
             ast.BitAnd: "__and__", ast.BitOr: "__or__", ast.BitXor: "__xor__"}
# What the right side is asked where the left one has no such method.
TURNED = {ast.Add: "__radd__", ast.Sub: "__rsub__", ast.Mult: "__rmul__"}
IN_PLACE = {ast.Add: "__iadd__", ast.Sub: "__isub__", ast.Mult: "__imul__"}
ORDERS = {"Lt": "__lt__", "Le": "__le__", "Gt": "__gt__", "Ge": "__ge__"}
VOID = T("void")


class Lowering(Calls):
    def __init__(self, declared, file):
        self.d = declared
        self.types = declared.types
        self.file = file
        self.last = False
        self.function = None
        # What each name stands for here: a local, or a part of an element that a loop walks.
        self.scope = {}
        self.pre = []
        self.narrowed = {}
        self.line = 0
        self.temps = 0
        self.libraries = set()
        self.this = None
        self.extra = {}
        self.hints = {}
        # The functions that are called, in the order in which they are found.
        self.reached = []
        self.known = set()
        self.entry = None
        # Whether a value can only be found where it stands, not in a step before the statement.
        self.fixed = 0

    # ---- pieces of Core

    def core(self, t, k):
        return {"t": t, "l": self.line, "k": k}

    def op(self, t, name, *args):
        return self.core(t, {"Op": [name, list(args)]})

    def int(self, n):
        return self.core(INT, {"Int": n})

    def bool(self, b):
        return self.core(BOOL, {"Bool": b})

    def str(self, s):
        t = T("str")
        t.long, t.single = len(s) != 1, len(s) == 1
        return self.core(t, {"Str": s})

    def word(self, s):
        """A text that an operation is told, of any length."""
        t = T("str")
        t.long = True
        return self.core(t, {"Str": s})

    def null(self):
        return self.core(NONE, "Null")

    def local(self, name, t):
        return self.core(t, {"Local": name})

    def binary(self, op, l, r, t=BOOL):
        if op in ("Eq", "Ne") and r["k"] == {"Int": 0} and isinstance(l["k"], dict) and "Op" in l["k"] and l["k"]["Op"][0] == "math.floor_mod" \
                and "Int" in l["k"]["Op"][1][1]["k"]:
            # Whether nothing is left does not depend on which way the quotient is rounded.
            l = self.core(INT, {"Binary": {"op": "Rem", "l": l["k"]["Op"][1][0], "r": l["k"]["Op"][1][1]}})
        return self.core(t, {"Binary": {"op": op, "l": l, "r": r}})

    def logic(self, both, l, r):
        return self.core(BOOL, {"Logic": {"and": both, "l": l, "r": r}})

    def negate(self, e):
        k = e["k"]
        if isinstance(k, dict):
            if "Bool" in k:
                return self.bool(not k["Bool"])
            if "Unary" in k and k["Unary"]["op"] == "Not":
                return k["Unary"]["e"]
            if "Binary" in k and self.con(k["Binary"]["l"]) == "int" and k["Binary"]["op"] in MIRROR:
                other = {"Lt": "Ge", "Ge": "Lt", "Gt": "Le", "Le": "Gt", "Eq": "Ne", "Ne": "Eq"}[k["Binary"]["op"]]
                return self.core(BOOL, {"Binary": {**k["Binary"], "op": other}})
            if "Binary" in k and k["Binary"]["op"] in ("Eq", "Ne"):
                other = {"Eq": "Ne", "Ne": "Eq"}[k["Binary"]["op"]]
                return self.core(BOOL, {"Binary": {**k["Binary"], "op": other}})
        return self.core(BOOL, {"Unary": {"op": "Not", "e": e}})

    def con(self, e):
        return self.types.con(e["t"] if isinstance(e, dict) else e)

    def class_of(self, e):
        c = self.con(e) or ""
        return self.d.classes[c[6:]] if c.startswith("class:") else None

    def class_type(self, c):
        return self.types.new(("class", c.name), f"class:{c.name}")

    def new(self, node, tag, con=None, args=()):
        t = self.types.new((self.function.uid, id(node), tag), con, args)
        # What was not known when the program was read before.
        for a, b in zip(t.args, args):
            if self.con(a) is None and self.con(b) is not None:
                self.types.unify(a, b, node)
        return t

    def fresh(self, base):
        self.temps += 1
        return f"{base}#t{self.temps}"

    def unknown(self, node):
        """What stands for a value of a type that is not known yet."""
        if self.last:
            raise Refused(node, f"{ast.unparse(node)}, whose type nothing says; annotate it")
        return self.core(self.new(node, "unknown"), "Null")

    # ---- a value in a place of a type

    def to(self, e, t, node):
        """The value `e` as one of the type `t`."""
        types = self.types
        a, b = types.con(e["t"]), types.con(t)
        if a == "never":
            return e
        if a == "file":
            raise Refused(node, "a file that is kept or handed on")
        if b is None or a is None:
            if a == "none":
                types.unify(t, self.new(node, ("opt", id(t)), "opt", [self.new(node, ("some", id(t)))]), node)
                return self.core(t, "Null")
            if a in ("str", "float") and b is None:
                own = self.new(node, (a, id(t)), a)
                types.unify(t, own, node)
                return self.to(e, t, node)
            if e["t"] is not VOID:
                types.unify(t, e["t"], node)
            return e
        if b == "opt":
            if a == "none":
                return self.core(t, "Null")
            if a == "opt":
                types.unify(e["t"], t, node)
                return e
            some = types.arg(t)
            inner = self.to(e, some, node)
            return self.core(t, {"Cast": inner}) if types.con(some) in PRIMS or types.is_char(some) else inner
        if a == "opt":
            return self.to(self.present(e), t, node)
        if a == "none" or b == "none":
            if getattr(t, "key", None) is not None and b != "none":
                types.optional.add(t.key)
                raise Again()
            raise Refused(node, f"None where {show(t if a == 'none' else e['t'])} belongs")
        if a == "str" and b == "str":
            types.flags(e["t"], t)
            return self.text_as(e, t)
        if a == "tuple" and b == "list":
            types.round(own := T("list"))
            types.flags(own, t)
            item = types.find(t).args[0]
            parts = [self.to(self.part(self.held(e, node), i), item, node) for i in range(len(types.find(e["t"]).args))]
            return self.op(t, "list.with", *parts) if parts else self.op(t, "list.new")
        if a == b == "float":
            return e
        if a.startswith("class:") and b.startswith("class:"):
            if not self.class_of(e).extends(self.d.classes[b[6:]]):
                c = self.d.classes[b[6:]]
                if t.key is not None and c.extends(self.class_of(e)) is False:
                    shared = next((x for x in c.lineage() if self.class_of(e).extends(x) and not x.builtin), None)
                    if shared:
                        raise Refused(node, f"objects of {show(e['t'])} and {show(t)} in the same place; "
                                      f"annotate it with {shared.name}")
                raise Mismatch(node, f"{show(e['t'])} where {show(t)} belongs")
            return {**e, "t": e["t"]}
        if a == "int" and b == "float":
            return self.float(e, node)
        types.widen(t, e["t"])
        if a != b and {a, b} <= {"int", "float", "bool"}:
            raise Mismatch(node, f"values of the types {a} and {b} in the same place")
        types.unify(e["t"], t, node)
        return e

    def text_as(self, e, t):
        """A text as a character or as a string, as the place wants it."""
        types = self.types
        if types.is_char(e["t"]) and not types.is_char(t):
            k = e["k"]
            if isinstance(k, dict) and "Str" in k:
                return self.core(t, k)
            return self.op(t, "text", e)
        return e

    def long(self, e):
        """The text as a string, never as a character."""
        t = T("str")
        t.long = True
        return self.text_as(e, t)

    def present(self, e):
        """An optional value where it cannot be `None`."""
        t = self.types.find(e["t"])
        some = self.types.arg(t)
        if self.types.con(some) in PRIMS or self.types.is_char(some):
            return self.core(some, {"Cast": e})
        return {**e, "t": some}

    def solid(self, e):
        return self.present(e) if self.con(e) == "opt" else e

    def float(self, e, node):
        """A number as a float, for arithmetic."""
        e = self.solid(e)
        if self.con(e) == "float":
            return e
        if self.con(e) in ("int", "bool"):
            k = self.number(e, node)["k"]
            if isinstance(k, dict) and "Int" in k and abs(k["Int"]) < 1 << 53:
                return self.core(FLOAT, {"Float": repr(float(k["Int"]))})
            return self.core(FLOAT, {"Cast": self.number(e, node)})
        if self.con(e) is None:
            return {**e, "t": FLOAT}
        raise Refused(node, f"{show(e['t'])} where a number belongs")

    def number(self, e, node):
        """`True` is 1 in arithmetic."""
        e = self.solid(e)
        if self.con(e) == "bool":
            return self.core(INT, {"Cond": {"c": e, "t": self.int(1), "e": self.int(0)}})
        if self.con(e) in ("int", "float", None):
            return e
        if self.is_whole(e):
            return self.field(e, self.class_of(e), "value")
        raise Refused(node, f"{show(e['t'])} where a number belongs")

    def is_whole(self, e):
        """Whether it is a member of an `IntEnum`."""
        c = self.class_of(e)
        return bool(c) and c.whole

    def whole(self, node):
        """An int, as positions and counts are."""
        e = self.number(self.expr(node), node)
        if self.con(e) == "float":
            raise Refused(node, "a float where an int belongs")
        return e

    def text(self, e, node):
        """`str(e)`."""
        t = T("str")
        t.long = True
        c = self.con(e)
        if self.is_whole(e):
            return self.text(self.number(e, node), node)
        if c == "str":
            return self.long(e)
        if c == "none":
            return self.str("None")
        if c == "list" and self.types.find(e["t"]).round:
            return self.round_text(e, node)
        if c in ("fn", "stream"):
            raise Refused(node, f"the text of {show(e['t'])}")
        cls = self.class_of(e)
        if cls and cls.exception:
            m = cls.method("__str__")
            if m:
                return self.invoke(e, m, [], node)
            return self.op(t, "exc.message", e)
        return self.op(t, "text", e)

    def literal(self, e, node):
        """`repr(e)`."""
        t = T("str")
        t.long = True
        c = self.con(e)
        if c in ("int", "float", "bool", "none") or c == "list" and self.types.find(e["t"]).round:
            return self.text(e, node)
        if c in ("fn", "stream"):
            raise Refused(node, f"the text of {show(e['t'])}")
        return self.op(t, "literal", e)

    def round_text(self, e, node):
        """The text of a tuple whose length is not known: `(1,)`, `(1, 2)`."""
        if self.types.find(e["t"]).square:
            raise Refused(node, "the text of what is a list in one place and a tuple in another")
        e = self.held(e, node)
        p, item = f"it#x{self.number_of(node)}", self.types.find(e["t"]).args[0]
        s = self.op(T("stream", [item]), "stream", e)
        texts = self.op(T("stream", [self.long_type()]), "stream.map", s,
                        self.function_core([(p, item)], self.literal(self.local(p, item), node)))
        joined = self.op(self.long_type(), "stream.collect", texts, self.op(
            T("collector", [self.long_type(), self.long_type()]), "into.text", self.str(", ")))
        alone = self.binary("Eq", self.op(INT, "len", e), self.int(1))
        end = self.core(self.long_type(), {"Cond": {"c": alone, "t": self.word(",)"), "e": self.word(")")}})
        return self.concat([self.str("("), joined, end])

    def texted(self, node):
        """`str(node)`, which can be of one type or another, as only its text is asked for."""
        self.at(node)
        if isinstance(node, ast.IfExp):
            parts = (node.test, node.body, node.orelse)
        elif isinstance(node, ast.BoolOp) and len(node.values) == 2:
            first, second = node.values
            parts = (first, second, first) if isinstance(node.op, ast.And) else (first, first, second)
        elif isinstance(node, ast.Call) and isinstance(node.func, ast.Attribute) and node.func.attr == "get" \
                and len(node.args) == 2 and not node.keywords:
            of, (key, other) = node.func.value, node.args
            there = self.made(node, "there", lambda: ast.Compare(key, [ast.In()], [of]))
            parts = (there, self.made(node, "value", lambda: ast.Subscript(of, key, ast.Load())), other)
            if self.con(self.expr(of)) != "dict" or not self.simple(self.expr(of)) or not self.simple(self.expr(key)):
                parts = None
        else:
            parts = None
        if parts:
            test, one, other = parts
            with self.stays():
                known = dict(self.narrowed)
                self.narrow(test, True)
                a = self.expr(one)
                self.narrowed = dict(known)
                self.narrow(test, False)
                b = self.expr(other)
                self.narrowed = known
                kinds = {self.con(self.solid(a) if one is test else a), self.con(b)}
                if None in kinds and not self.last:
                    return self.word("")
                if len(kinds) > 1 and self.simple(self.expr(test)) | (test not in (one, other)):
                    c = self.truth(test)
                    self.narrow(test, True)
                    a = self.texted(one) if one is not test else self.text(self.solid(a), node)
                    self.narrowed = dict(known)
                    self.narrow(test, False)
                    b = self.texted(other)
                    self.narrowed = known
                    return self.core(self.long_type(), {"Cond": {"c": c, "t": a, "e": b}})
        return self.text(self.expr(node), node)

    def made(self, node, tag, build):
        """An expression that stands for a part of `node`, the same one each time."""
        key = ("made", id(node), tag)
        if key not in self.extra:
            e = build()
            for n in ast.walk(e):
                if isinstance(n, (ast.expr, ast.arg)) and not hasattr(n, "lineno"):
                    ast.copy_location(n, node)
            self.extra[key] = e
        return self.extra[key]

    @contextlib.contextmanager
    def stays(self):
        """What is found in here cannot be found in a step before the statement."""
        self.fixed += 1
        try:
            yield
        finally:
            self.fixed -= 1

    def held(self, e, node):
        """The value under a name, if it cannot be asked for again."""
        return e if self.simple(e) or self.con(e) is None else self.temporary("value", e, node)

    # ---- truth

    def truth(self, node):
        """The expression as a condition."""
        self.at(node)
        if isinstance(node, ast.BoolOp):
            both = isinstance(node.op, ast.And)
            known = dict(self.narrowed)
            out = self.truth(node.values[0])
            with self.stays():
                for i, v in enumerate(node.values[1:]):
                    self.narrow(node.values[i], both)
                    out = self.logic(both, out, self.truth(v))
            self.narrowed = known
            return out
        if isinstance(node, ast.UnaryOp) and isinstance(node.op, ast.Not):
            return self.negate(self.truth(node.operand))
        return self.is_true(self.expr(node), node)

    def is_true(self, e, node):
        c = self.con(e)
        if c == "bool" or c is None or c == "never":
            return e
        if c == "int":
            return self.binary("Ne", e, self.int(0))
        if c == "float":
            return self.binary("Ne", e, self.core(FLOAT, {"Float": "0.0"}))
        if c == "none":
            return self.bool(False)
        if c == "str":
            return self.negate(self.op(BOOL, "str.is_empty", self.long(e)))
        if c in ("list", "dict", "set", "deque"):
            return self.negate(self.op(BOOL, "is_empty", e))
        if c == "opt":
            there = self.binary("Ne", e, self.core(e["t"], "Null"))
            inner = self.is_true(self.present(e), node)
            if isinstance(inner["k"], dict) and inner["k"].get("Bool") is True:
                return there
            if not self.simple(e):
                e = self.held(e, node)
                there = self.binary("Ne", e, self.core(e["t"], "Null"))
                inner = self.is_true(self.present(e), node)
            return self.logic(True, there, inner)
        cls = self.class_of(e)
        if cls:
            if cls.method("__bool__"):
                return self.invoke(e, cls.method("__bool__"), [], node)
            if cls.method("__len__"):
                return self.binary("Ne", self.invoke(e, cls.method("__len__"), [], node), self.int(0))
            return self.bool(True)
        if c in ("tuple", "captures", "pattern"):
            return self.bool(True)
        raise Refused(node, f"{show(e['t'])} as a condition")

    @staticmethod
    def simple(e):
        """Whether evaluating it twice is the same as once, and as cheap."""
        k = e["k"]
        if k in ("This", "Null"):
            return True
        if not isinstance(k, dict):
            return False
        (name, v), = k.items()
        if name in ("Local", "Int", "Str", "Float", "Bool", "Char", "Static", "Enum"):
            return True
        if name == "Field":
            return Lowering.simple(v["obj"])
        if name == "Cast":
            return Lowering.simple(v)
        if name == "Op" and v[0] in ("tuple.get", "entry.key", "entry.value", "len", "str.len", "list.at", "str.at", "text",
                                           "args.value",
                                           "match.text", "match.maybe"):
            return all(Lowering.simple(x) for x in v[1])
        if name == "Binary" and v["op"] in ("Add", "Sub", "Mul"):
            return Lowering.simple(v["l"]) and Lowering.simple(v["r"])
        return False

    def narrow(self, test, truth):
        """What a test shows about the classes of locals, where it came out as `truth`."""
        if isinstance(test, ast.UnaryOp) and isinstance(test.op, ast.Not):
            return self.narrow(test.operand, not truth)
        if isinstance(test, ast.BoolOp) and isinstance(test.op, ast.And) == truth:
            for v in test.values:
                self.narrow(v, truth)
        if truth and isinstance(test, ast.Call) and isinstance(test.func, ast.Name) and test.func.id == "isinstance" \
                and isinstance(test.args[0], ast.Name) and isinstance(test.args[1], ast.Name):
            c = self.d.classes.get(test.args[1].id)
            if c:
                self.narrowed[getattr(test.args[0], "web", test.args[0].id)] = c

    # ---- expressions

    def at(self, node):
        self.line = getattr(node, "lineno", self.line)

    def expr(self, node):
        self.at(node)
        how = getattr(self, "e_" + type(node).__name__, None)
        if how is None:
            raise Refused(node, WORDS.get(type(node).__name__, f"the expression {ast.unparse(node)}"))
        return how(node)

    def expr_for(self, node, t, at):
        """The value of `node` in a place of the type `t`, which a container written there takes over."""
        if isinstance(node, HINTED):
            self.hints[id(node)] = t
        return self.to(self.named_function(node, t) or self.expr(node), t, at)

    def named_function(self, node, t):
        """`len` or `str.strip`, a function of Python's, as a value of the function type `t`."""
        name = node.value if isinstance(node, ast.Attribute) else node
        if not isinstance(name, ast.Name) or not self.is_builtin(name) or self.con({"t": t}) != "fn" \
                or name is not node and name.id != "str":
            return None
        return self.lambda_(self.as_lambda(node), self.types.find(t).args[:-1])

    def container(self, node, con, args):
        """The type of a container that is written or made at `node`."""
        t = self.hints.get(id(node))
        if t is not None:
            t = self.types.find(t)
            if t.con == "opt":
                t = self.types.arg(t)
            if t.con == con and (con != "tuple" or len(t.args) == len(node.elts)):
                return t
        t = self.new(node, con, con, [self.new(node, a) for a in args])
        if con == "list" and isinstance(node, ast.Tuple):
            t = self.new(node, "round", "list", [self.new(node, a) for a in args])
            self.types.round(t)
        return t

    def e_Constant(self, node):
        v = node.value
        if v is None:
            return self.null()
        if isinstance(v, bool):
            return self.bool(v)
        if isinstance(v, int):
            if not -(1 << 63) <= v < 1 << 63:
                raise Refused(node, "an int of more than 64 bits")
            return self.int(v)
        if isinstance(v, float):
            return self.core(FLOAT, {"Float": repr(v) if v != float("inf") else "Infinity"})
        if isinstance(v, str):
            return self.str(v)
        raise Refused(node, f"the constant {v!r}")

    def e_Name(self, node):
        name = getattr(node, "web", node.id)
        if (inner := self.inner_function(node.id)) and name not in self.scope:
            return self.function_value(node, inner)
        if name in self.scope:
            e = self.scope[name]()
            c = self.narrowed.get(name)
            if c and self.class_of(self.solid(e)) is not c:
                e = self.solid(e)
                return self.core(self.class_type(c), {"Cast": e}) if c.extends(self.class_of(e)) else e
            return e
        if node.id in self.d.globals:
            return self.core(self.d.globals[node.id], {"Static": self.home(node.id)})
        library = self.d.library(node)
        if node.id in self.d.functions:
            return self.function_value(node, self.d.functions[node.id])
        if library:
            return self.library_value(library, node)
        if node.id in self.d.classes:
            raise Refused(node, f"the class {node.id} as a value")
        raise Refused(node, f"the name {node.id}")

    @staticmethod
    def home(name):
        """Where a value of a module is: `shapes.LIMIT` is `LIMIT` of `shapes`."""
        module, _, name = name.rpartition(".")
        return {"class": module or MODULE, "name": name}

    def inner_function(self, name):
        """The function of this name that is written inside of this one, or beside it in the one around."""
        f = self.function
        while f is not None:
            if name in f.inner:
                return f.inner[name]
            f = f.outer
        return None

    def function_value(self, node, f):
        f = self.callee(f, node)
        params = [(self.fresh(p.split("#")[0]), t) for p, t in f.params]
        if f.rest:
            raise Refused(node, f"{f.name}, which takes any number of values, as a value")
        self.still(f, node)
        call = self.call_function(f, [self.local(p, t) for p, t in params], node)
        return self.function_core(params, call, self.new(node, "fn", "fn", [*(t for _, t in params), f.ret]))

    def still(self, f, node):
        """A function that is kept has what is around it: in Python its variables, here their values."""
        body = self.function.node.body
        for name in f.captures:
            self.unchanged(name.split("#")[0], f.node, body, node)

    def unchanged(self, name, made, body, node):
        """Refuses a function that is `made` somewhere in the body if `name` can change after that."""
        def look(body, again):
            seen = False
            for s in body:
                inside_ = any(n is made for n in ast.walk(s))
                stored = any(n.id == name and isinstance(n.ctx, ast.Store) for n in names(s))
                if stored and (seen or again and not inside_):
                    raise Refused(node, f"a function that is kept and has {name}, which gets another value after that")
                if inside_:
                    loop = isinstance(s, (ast.For, ast.While))
                    if stored and loop:
                        raise Refused(node, f"a function that is kept and has {name}, which gets another value after that")
                    for _, b in blocks_of(s):
                        if any(n is made for x in b for n in ast.walk(x)):
                            look(b, again)
                    seen = True
        look(body, False)

    def function_core(self, params, result, t=None, before=()):
        fn = t or T("fn", [*(t for _, t in params), result["t"]])
        body = "Expr" if self.con(result) == "none" else "Return"
        return self.core(fn, {"Lambda": {
            "params": [{"name": p, "ty": t} for p, t in params], "body": [*before, {"l": self.line, "k": {body: result}}]}})

    def of_element(self, find):
        """What `find` gives for an element, with the steps before it, which are the function's own."""
        outer, self.pre, fixed, self.fixed = self.pre, [], self.fixed, 0
        out = find()
        before, self.pre, self.fixed = self.pre, outer, fixed
        return out, before

    def e_Attribute(self, node):
        library = self.d.library(node)
        if library:
            return self.library_value(library, node)
        if node.attr == "__name__" and isinstance(node.value, ast.Call) and isinstance(node.value.func, ast.Name) and node.value.func.id == "type":
            return self.class_word(self.solid(self.expr(node.value.args[0])), node)
        if node.attr == "__class__" or node.attr == "__name__" and isinstance(node.value, ast.Attribute) and node.value.attr == "__class__":
            if node.attr == "__class__":
                raise Refused(node, "the class of an object as a value")
            return self.class_word(self.solid(self.expr(node.value.value)), node)
        if isinstance(node.value, ast.Name) and node.value.id in self.d.classes \
                and getattr(node.value, "web", node.value.id) not in self.scope:
            c = self.d.classes[node.value.id]
            if c.kind == "enum" and node.attr in dict(c.members):
                return self.core(self.class_type(c), {"Enum": {"class": c.core, "name": node.attr}})
            return self.static(c, node)
        e = self.solid(self.expr(node.value))
        if self.con(e) is None:
            return self.unknown(node)
        if self.con(e) == "args":
            return self.argument_of(e, node)
        c = self.class_of(e)
        if c is None:
            raise Refused(node, f"the attribute {node.attr} of {show(e['t'])}")
        if c.kind == "enum" and node.attr == "name":
            t = T("str")
            t.long = True
            return self.op(t, "enum.name", e)
        owner = c.field(node.attr)
        if owner:
            return self.field(e, owner, node.attr)
        m = c.method(node.attr)
        if m and m.property:
            return self.invoke(e, m, [], node)
        if c.static(node.attr):
            return self.varied(e, c, node) if node.attr in c.static(node.attr).varied else self.static(c, node)
        if m:
            raise Refused(node, f"the method {node.attr} as a value")
        raise Refused(node, f"the attribute {node.attr} of {c.name}")

    def class_word(self, e, node):
        """`type(e).__name__`"""
        c = self.con(e)
        if self.class_of(e):
            return self.op(self.long_type(), "class.name", self.op(T(), "class_of", e))
        if c is None:
            return self.unknown(node)
        return self.word({"none": "NoneType", "fn": "function"}.get(c, c))

    def field(self, e, owner, name):
        return self.core(owner.fields[name], {"Field": {"obj": e, "class": owner.core, "name": name}})

    def varied(self, e, c, node):
        """An attribute of the class that classes below it have their own value of: each object is asked."""
        t = self.types.new(("varied", node.attr, next(k for k in reversed(list(c.lineage())) if node.attr in k.statics).name))
        for k in self.d.classes.values():
            if k.extends(c.static(node.attr)) and node.attr in k.statics:
                self.types.unify(t, k.statics[node.attr][0], node)
        self.extra.setdefault("varied", set()).add(node.attr)
        return self.core(t, {"Call": {"class": self.class_of(e).core, "on": e["t"], "method": f"{node.attr}/0", "recv": e, "args": [],
                                      "direct": False, "targs": []}})

    def static(self, c, node):
        owner = c.static(node.attr)
        if owner is None:
            raise Refused(node, f"{node.attr} of the class {c.name}")
        return self.core(owner.statics[node.attr][0], {"Static": {"class": owner.core, "name": node.attr}})

    def e_List(self, node):
        t = self.container(node, "list", ["item"])
        if any(isinstance(x, ast.Starred) for x in node.elts):
            return self.spread(node, node.elts, t)
        return self.op(t, "list.new") if not node.elts else self.op(t, "list.with", *self.elements(node.elts, t))

    def e_Set(self, node):
        t = self.container(node, "set", ["item"])
        return self.op(t, "set.with", *self.elements(node.elts, t))

    def spread(self, node, items, t):
        """`[a, *b, c]`: the parts one after the other."""
        out, some = None, []

        def join(e):
            return e if out is None else self.op(t, "list.joined", out, e)
        for x in items:
            if isinstance(x, ast.Starred):
                if some:
                    out = join(self.op(t, "list.with", *self.elements(some, t)))
                    some = []
                e = self.whole_list(x.value, t, node)
                out = join(e)
            else:
                some.append(x)
        return join(self.op(t, "list.with", *self.elements(some, t))) if some else out

    def whole_list(self, node, t, at):
        """The elements of anything that a loop can walk, as a list of the type `t`."""
        s = self.stream_of(self.iterate(node), self.types.find(t).args[0], at)
        of = self.bare(s)
        return of if self.con(of) == "list" else self.collect(s, "into.list", t, at)

    def elements(self, items, t):
        out = []
        item = self.types.find(t).args[0]
        for x in items:
            if isinstance(x, HINTED):
                self.hints[id(x)] = item
            out.append(self.named_function(x, item) or self.expr(x))
        self.common(item, out, items)
        out = [self.to(e, item, x) for e, x in zip(out, items)]
        # What is known at the end holds for the first ones too.
        return [self.again(e, self.types.find(t).args[0]) for e in out]

    def common(self, item, values, nodes):
        """Objects of several classes are of the one that all of them extend."""
        classes = [c for e in values if (c := self.class_of(e))]
        if self.con(item) is None and len(classes) == len(values) and len({c.name for c in classes}) > 1:
            shared = next((c for c in classes[0].lineage() if all(k.extends(c) for k in classes)), None)
            if shared is None or shared.builtin:
                raise Refused(nodes[0], "objects of classes that have nothing in common in one list")
            self.types.unify(item, self.class_type(shared), nodes[0])

    def again(self, e, t):
        return self.text_as(e, t) if self.con(e) == "str" and self.con(t) == "str" else e

    def e_Tuple(self, node):
        parts = []
        hint = self.hints.get(id(node))
        # One that is asked for the element at any place.
        row = (self.function.uid, id(node), "tuple") in self.types.lists
        if row or not node.elts or any(isinstance(x, ast.Starred) for x in node.elts) or hint is not None and self.con(hint) == "list":
            t = self.container(node, "list", ["item"])
            self.types.flags(self.types.round(T("list")), t)
            if any(isinstance(x, ast.Starred) for x in node.elts):
                return self.spread(node, node.elts, t)
            return self.op(t, "list.with", *self.elements(node.elts, t)) if node.elts else self.op(t, "list.new")
        types = self.container(node, "tuple", range(len(node.elts))).args
        for x, t in zip(node.elts, types):
            parts.append((self.expr_for(x, t, x), t))
        t = self.container(node, "tuple", range(len(node.elts)))
        return self.op(t, "tuple.new", *(self.again(e, t) for e, t in parts))

    def e_Dict(self, node):
        t = self.container(node, "dict", ["key", "value"])
        self.types.find(t).plain = True
        if not node.keys:
            return self.op(t, "map.new_linked")
        items = []
        for k, v in zip(node.keys, node.values):
            if k is None:
                raise Refused(node, "a ** in a dict")
            items += [self.expr_for(k, self.types.find(t).args[0], k), self.expr_for(v, self.types.find(t).args[1], v)]
        items = [self.again(e, self.types.find(t).args[i % 2]) for i, e in enumerate(items)]
        return self.op(t, "map.linked_of", *items)

    def e_JoinedStr(self, node):
        parts = []
        for v in node.values:
            parts.append(self.str(v.value) if isinstance(v, ast.Constant) else self.formatted(v))
        return self.glued(parts)

    def glued(self, parts):
        """The parts as one text, those that are constants together."""
        return self.concat(parts)

    def concat(self, parts):
        t = T("str")
        t.long = True
        if len(parts) == 1 and self.con(parts[0]) == "str":
            return self.long(parts[0])
        return self.core(t, {"Concat": parts}) if parts else self.str("")

    def formatted(self, v):
        self.at(v.value)
        if v.conversion == -1 and v.format_spec is None:
            return self.texted(v.value)
        e = self.expr(v.value)
        if self.con(e) is None:
            return self.unknown(v.value)
        if v.conversion == ord("r"):
            e = self.literal(e, v)
        elif v.conversion != -1:
            e = self.text(e, v)
        if v.format_spec is None:
            return self.text(e, v)
        spec, inner = "", []
        for p in v.format_spec.values:
            if isinstance(p, ast.Constant):
                spec += p.value
            else:
                spec += "{}"
                inner.append(self.whole(p.value))
        return self.laid_out(e, spec, inner, v)

    def e_IfExp(self, node):
        c = self.truth(node.test)
        known = dict(self.narrowed)
        hint = self.hints.get(id(node))
        for x in (node.body, node.orelse):
            if isinstance(x, HINTED) and hint is not None:
                self.hints[id(x)] = hint
        with self.stays():
            self.narrow(node.test, True)
            a = self.expr(node.body)
            self.narrowed = dict(known)
            self.narrow(node.test, False)
            b = self.expr(node.orelse)
            self.narrowed = known
            t = self.new(node, "result")
            a, b = self.to(a, t, node.body), self.to(b, t, node.orelse)
        return self.core(t, {"Cond": {"c": c, "t": self.again(a, t), "e": self.again(b, t)}})

    def e_BoolOp(self, node):
        known = dict(self.narrowed)
        kinds, both = [], isinstance(node.op, ast.And)
        with self.stays():
            for v in node.values[1:]:
                self.narrow(v, both)
            self.narrowed = dict(known)
            for i, v in enumerate(node.values):
                if i:
                    kinds.append(self.con(self.expr(v)))
                self.narrow(v, both)
        self.narrowed = dict(known)
        kinds.append(self.con(self.expr(node.values[0])) if any(k not in ("bool", None) for k in kinds) else
                     self.con(self.expr(node.values[0])))
        if all(k in ("bool", None) for k in kinds):
            return self.truth(node)
        *before, last = node.values
        first = before[0] if len(before) == 1 else self.made(node, "before", lambda: ast.BoolOp(node.op, before))
        first = self.held(self.expr(first), node)
        t = self.new(node, "result")
        test = self.is_true(first, node)
        with self.stays():
            for v in before:
                self.narrow(v, both)
            other = self.expr_for(last, t, node)
            self.narrowed = known
        here = self.to(first if both else self.solid(first), t, node)
        here, other = self.again(here, t), self.again(other, t)
        return self.core(t, {"Cond": {"c": test, "t": other if both else here, "e": here if both else other}})

    def e_UnaryOp(self, node):
        if isinstance(node.op, ast.Not):
            return self.negate(self.truth(node.operand))
        e = self.solid(self.expr(node.operand))
        c = self.class_of(e)
        if c and isinstance(node.op, ast.USub) and c.method("__neg__"):
            return self.invoke(e, c.method("__neg__"), [], node)
        e = self.number(e, node)
        if isinstance(node.op, ast.UAdd):
            return e
        k = e["k"]
        if isinstance(node.op, ast.USub):
            if isinstance(k, dict) and "Int" in k:
                return self.int(-k["Int"])
            if isinstance(k, dict) and "Float" in k and not k["Float"].startswith("-"):
                return self.core(FLOAT, {"Float": "-" + k["Float"]})
            return self.core(e["t"], {"Unary": {"op": "Neg", "e": e}})
        if self.con(e) == "float":
            raise Refused(node, "~ of a float")
        return self.core(INT, {"Unary": {"op": "BitNot", "e": e}})

    def e_BinOp(self, node):
        if isinstance(node.op, ast.Mod) and isinstance(node.left, ast.Constant) and isinstance(node.left.value, str):
            return self.percent(node)
        if isinstance(node.op, (ast.Add, ast.Mult, ast.BitOr, ast.Sub, ast.BitAnd)):
            for x in (node.left, node.right):
                if isinstance(x, (ast.List, ast.ListComp, ast.Tuple, ast.Set, ast.SetComp)) and id(node) in self.hints:
                    self.hints[id(x)] = self.hints[id(node)]
        l, r = self.expr(node.left), self.expr(node.right)
        return self.arithmetic(node.op, l, r, node)

    def arithmetic(self, op, l, r, node):
        l, r = self.solid(l), self.solid(r)
        a, b = self.con(l), self.con(r)
        if a is None or b is None:
            return self.unknown(node)
        kind = type(op)
        for x, y, how in ((l, r, OPERATORS), (r, l, TURNED)):
            c = self.class_of(x)
            m = c and kind in how and c.method(how[kind])
            if m:
                m = self.callee(m, node)
                return self.invoke(x, m, [self.to(y, m.params[0][1], node)], node)
        if a == "str" and b == "str" and kind is ast.Add:
            parts = []
            for x in (l, r):
                k = x["k"]
                parts += k["Concat"] if isinstance(k, dict) and "Concat" in k else [x]
            return self.concat(parts)
        if kind is ast.Mod and a == "str":
            raise Refused(node, "the % that formats a text; use an f-string")
        if kind is ast.Add and {a, b} <= {"list", "tuple"}:
            if a == b == "tuple":
                parts = [self.part(self.held(x, node), i) for x in (l, r) for i in range(len(self.types.find(x["t"]).args))]
                return self.op(self.new(node, "joined", "tuple", [x["t"] for x in parts]), "tuple.new", *parts)
            t = l["t"] if a == "list" else r["t"]
            l, r = self.to(l, t, node), self.to(r, t, node)
            return self.op(t, "list.joined", l, r)
        if kind is ast.Mult and "tuple" in (a, b):
            x = l if a == "tuple" else r
            t = self.types.round(self.new(node, "repeated", "list", [self.new(node, "repeated item")]))
            l, r = (self.to(y, t, node) if y is x else y for y in (l, r))
            a, b = self.con(l), self.con(r)
        if kind is ast.Mult and {a, b} & {"str", "list"}:
            x, n = (l, r) if a in ("str", "list") else (r, l)
            n = self.number(n, node)
            if not self.natural(n):
                n = self.op(INT, "math.max", n, self.int(0))
            if self.con(x) == "str":
                return self.op(self.long_type(), "str.repeat", self.long(x), n)
            k = x["k"]
            if isinstance(k, dict) and "Op" in k and k["Op"][0] == "list.with" and len(k["Op"][1]) == 1:
                return self.op(x["t"], "list.copies", n, k["Op"][1][0])
            return self.op(x["t"], "list.repeated", x, n)
        if a == "set" and b == "set":
            name = {ast.BitAnd: "set.common", ast.BitOr: "set.union", ast.Sub: "set.without", ast.BitXor: "set.either"}.get(kind)
            if name:
                self.types.unify(l["t"], r["t"], node)
                return self.op(l["t"], name, l, r)
        l, r = self.number(l, node), self.number(r, node)
        ints = self.con(l) == self.con(r) == "int"
        if kind in ARITHMETIC:
            if ints:
                return self.binary(ARITHMETIC[kind], l, r, INT)
            if kind in (ast.Add, ast.Sub, ast.Mult):
                return self.binary(ARITHMETIC[kind], self.float(l, node), self.float(r, node), FLOAT)
        if kind is ast.Div:
            name = "int.quotient" if ints else "float.quotient"
            return self.op(FLOAT, name, self.float(l, node), self.float(r, node))
        if kind in (ast.FloorDiv, ast.Mod):
            name = "floor_div" if kind is ast.FloorDiv else "floor_mod"
            return self.op(INT if ints else FLOAT, f"math.{name}", *((l, r) if ints else (self.float(x, node) for x in (l, r))))
        if kind is ast.Pow:
            if ints and not (isinstance(r["k"], dict) and r["k"].get("Int", 0) < 0):
                return self.op(INT, "int.power", l, r)
            return self.op(FLOAT, "math.pow", self.float(l, node), self.float(r, node))
        if ints and kind in (ast.LShift, ast.RShift):
            return self.binary("Shl" if kind is ast.LShift else "Shr", l, r, INT)
        raise Refused(node, f"{ast.unparse(node)}, on {show(l['t'])} and {show(r['t'])}")

    @staticmethod
    def natural(e):
        k = e["k"]
        return isinstance(k, dict) and ("Int" in k and k["Int"] >= 0 or "Op" in k and k["Op"][0] in ("len", "str.len"))

    def e_Compare(self, node):
        left = self.expr(node.left)
        out = None
        for i, (op, right) in enumerate(zip(node.ops, node.comparators)):
            if isinstance(op, (ast.In, ast.NotIn)):
                r = right
            else:
                if isinstance(right, HINTED[:-1]) and self.con(left) in ("list", "tuple", "dict", "set"):
                    self.hints[id(right)] = left["t"]
                with self.stays() if i else contextlib.nullcontext():
                    r = self.expr(right)
            if i + 1 < len(node.ops) and not self.simple(r):
                r = self.held(r, node)
            one = self.compare(op, left, r, node)
            out = one if out is None else self.logic(True, out, one)
            left = r
        return out

    def compare(self, op, l, r, node):
        kind = type(op)
        if kind in (ast.In, ast.NotIn):
            e = self.contains(l, r, node)
            return self.negate(e) if kind is ast.NotIn else e
        a, b = self.con(l), self.con(r)
        if kind in (ast.Is, ast.IsNot) or "none" in (a, b) and kind in (ast.Eq, ast.NotEq):
            name = "Eq" if kind in (ast.Is, ast.Eq) else "Ne"
            if "none" not in (a, b):
                if not (self.class_of(self.solid(l)) and self.class_of(self.solid(r))) and None not in (a, b):
                    raise Refused(node, "`is` between values that are not objects")
                return self.binary(name, l, r)
            e = r if a == "none" else l
            if self.con(e) == "none":
                return self.bool(name == "Eq")
            if self.con(e) not in ("opt", None):
                # A value that is never `None`.
                return self.bool(name == "Ne")
            return self.binary(name, e, self.core(e["t"], "Null"))
        name = COMPARE[kind]
        if a is None or b is None:
            return self.unknown_bool()
        if name in ("Eq", "Ne") and "opt" in (a, b):
            t = l["t"] if a == "opt" else r["t"]
            e = self.op(BOOL, "equals", self.to(l, t, node), self.to(r, t, node))
            return self.negate(e) if name == "Ne" else e
        l, r = self.solid(l), self.solid(r)
        a, b = self.con(l), self.con(r)
        c = self.class_of(l)
        if self.is_whole(l) != self.is_whole(r):
            l, r = self.number(l, node), self.number(r, node)
            a, b, c = self.con(l), self.con(r), None
        if c:
            return self.compare_objects(name, l, r, c, node)
        if {a, b} <= {"int", "float", "bool"}:
            if a == b == "bool" and name in ("Eq", "Ne"):
                return self.binary(name, l, r)
            l, r = self.number(l, node), self.number(r, node)
            if self.con(l) != self.con(r):
                l, r = self.float(l, node), self.float(r, node)
            return self.binary(name, l, r)
        if a != b:
            raise Refused(node, f"a comparison of {show(l['t'])} and {show(r['t'])}")
        if a == "str":
            if self.types.is_char(l["t"]) and self.types.is_char(r["t"]):
                return self.binary(name, self.character(l), self.character(r))
            l, r = self.long(l), self.long(r)
        elif a == "tuple":
            if len(self.types.find(l["t"]).args) != len(self.types.find(r["t"]).args):
                raise Refused(node, "a comparison of tuples of two lengths")
            if name in ("Eq", "Ne") and (made := self.by_parts(l, r, node)) is not None:
                return self.negate(made) if name == "Ne" else made
            r = self.to(r, l["t"], node)
        else:
            self.types.unify(l["t"], r["t"], node)
        if name in ("Eq", "Ne"):
            e = self.op(BOOL, "equals", l, r)
            return self.negate(e) if name == "Ne" else e
        if a == "set":
            # Whether one has all that the other one has.
            within = self.op(BOOL, "set.within", *((l, r) if name in ("Lt", "Le") else (r, l)))
            if name in ("Le", "Ge"):
                return within
            if not self.simple(l) or not self.simple(r):
                raise Refused(node, f"{ast.unparse(node)}: give the sets names first")
            return self.logic(True, within, self.negate(self.op(BOOL, "equals", l, r)))
        return self.binary(name, self.op(INT, "compare", l, r), self.int(0))

    def by_parts(self, l, r, node):
        """The comparison of tuples of which one is written out, part by part."""
        parts = [e["k"]["Op"][1] if isinstance(e["k"], dict) and "Op" in e["k"] and e["k"]["Op"][0] == "tuple.new" else None
                 for e in (l, r)]
        other = r if parts[0] else l
        if parts[0] is None and parts[1] is None or not all(self.simple(x) for x in (*(parts[0] or parts[1]), other)):
            return None
        out = None
        n = len(self.types.find(l["t"]).args)
        for i in range(n):
            one = self.compare(ast.Eq(), self.part(l, i), self.part(r, i), node)
            out = one if out is None else self.logic(True, out, one)
        return out

    def character(self, e):
        k = e["k"]
        if isinstance(k, dict) and "Str" in k and len(k["Str"]) == 1:
            return self.core(e["t"], {"Char": ord(k["Str"])})
        return e

    def unknown_bool(self):
        return self.core(BOOL, {"Bool": True})

    def compare_objects(self, name, l, r, c, node):
        self.to(r, self.class_type(next(x for x in reversed(list(c.lineage())) if not x.builtin)), node)
        if name in ("Eq", "Ne"):
            e = self.op(BOOL, "equals", l, r)
            return self.negate(e) if name == "Ne" else e
        if c.whole:
            self.ordered(l["t"], node)
            return self.binary(name, self.op(INT, "compare", l, r), self.int(0))
        m = c.method(ORDERS[name])
        others = [x for x in ORDERS.values() if x != "__lt__" and c.method(x)]
        if c.method("__cmp__") and not others and (c.total or name in ("Lt", "Gt")):
            return self.binary(name, self.three_way(l, r, node), self.int(0))
        if m:
            return self.invoke(l, m, [r], node)
        m = c.method(ORDERS[MIRROR[name]])
        if m:
            return self.invoke(r, m, [l], node)
        if c.total:
            c = next(k for k in c.lineage() if k.total)
            if any(c.method(ORDERS[x]) for x in (OPPOSITE[name], MIRROR[OPPOSITE[name]])):
                return self.negate(self.compare_objects(OPPOSITE[name], l, r, c, node))
        if c.data and c.data["order"]:
            return self.binary(name, self.op(INT, "compare", l, r), self.int(0))
        raise Refused(node, f"{ast.unparse(node)}: {c.name} has no such order")

    def contains(self, l, right, node):
        if isinstance(right, (ast.Tuple, ast.List, ast.Set)) and right.elts and self.simple(l) and len(right.elts) <= 6:
            out = None
            for x in right.elts:
                one = self.compare(ast.Eq(), l, self.expr(x), node)
                out = one if out is None else self.logic(False, out, one)
            return out
        if isinstance(right, ast.Call) and isinstance(right.func, ast.Name) and right.func.id == "range" and self.simple(l) \
                and len(right.args) < 3:
            low, high = self.range(right)[:2]
            return self.logic(True, self.binary("Ge", l, low), self.binary("Lt", l, high))
        r = self.solid(self.expr(right))
        c = self.con(r)
        if c is None:
            return self.unknown_bool()
        if c == "str":
            return self.op(BOOL, "str.contains", self.long(r), self.character(self.solid(l)))
        if c in ("list", "set", "dict", "deque"):
            item = self.types.find(r["t"]).args[0]
            x = self.to(l, item, node)
            return self.op(BOOL, "map.has" if c == "dict" else "has", r, x)
        cls = self.class_of(r)
        if cls and cls.method("__contains__"):
            m = cls.method("__contains__")
            return self.invoke(r, m, [self.to(l, m.params[0][1], node)], node)
        raise Refused(node, f"`in` on {show(r['t'])}")

    def e_Subscript(self, node):
        if self.is_argv(node):
            part = self.argv_list(node)
            if part:
                return part
        elif self.is_argv(node.value) and isinstance(node.slice, ast.Constant) and isinstance(node.slice.value, int) and node.slice.value >= 0:
            return self.op(self.argument_type(), "sys.arg", self.int(node.slice.value))
        c = self.d.classes.get(node.value.id) if isinstance(node.value, ast.Name) else None
        if c and c.kind == "enum" and isinstance(node.slice, ast.Constant) and node.slice.value in dict(c.members):
            return self.core(self.class_type(c), {"Enum": {"class": c.core, "name": node.slice.value}})
        e = self.solid(self.expr(node.value))
        c = self.con(e)
        if c is None:
            return self.unknown(node)
        if isinstance(node.slice, ast.Slice):
            return self.slice(e, node)
        if c in ("list", "deque"):
            return self.op(self.types.find(e["t"]).args[0], "list.at", e, self.whole(node.slice))
        if c == "str":
            t = T("str")
            t.single = True
            if self.types.is_char(e["t"]):
                raise Refused(node, "an index into a single character")
            return self.op(t, "str.at", e, self.whole(node.slice))
        if c == "dict":
            key, value = self.types.find(e["t"]).args
            k = self.expr_for(node.slice, key, node)
            if self.is_counter(e):
                return self.op(value, "map.get_or", e, k, self.int(0))
            made = self.default_of(e, node)
            if made is not None:
                fn = self.function_core([(self.fresh("key"), key)], self.to(made, value, node))
                return self.op(value, "map.compute_if_absent", e, k, fn)
            return self.op(value, "map.at", e, k)
        cls = self.class_of(e)
        if c == "tuple" or cls and cls.tuple:
            i = self.expr(node.slice)["k"]
            parts = self.types.find(e["t"]).args if c == "tuple" else self.data_fields(cls)[0]
            n = len(parts)
            if not (isinstance(i, dict) and "Int" in i and -n <= i["Int"] < n):
                if c == "tuple":
                    # Its elements have one type: it is a list.
                    self.as_list(e, node)
                raise Refused(node, "an index into a tuple that is not a constant")
            return self.part(e, i["Int"] % n) if c == "tuple" else self.field(e, cls.field(parts[i["Int"]][0]), parts[i["Int"]][0])
        if cls and cls.method("__getitem__"):
            m = self.callee(cls.method("__getitem__"), node)
            return self.invoke(e, m, [self.expr_for(node.slice, m.params[0][1], node)], node)
        raise Refused(node, f"an index into {show(e['t'])}")

    def as_list(self, e, node):
        """Has the place that a tuple comes from hold lists, if its parts are of one type."""
        t = e["t"]
        while t.up is not None and t.key is None:
            t = t.up
        if t.key is None or t.key in self.types.lists:
            raise Refused(node, f"{show(e['t'])} as a sequence; make it a list")
        self.types.lists.add(t.key)
        raise Again()

    def part(self, e, i, name=None):
        t = self.types.find(e["t"]).args[i]
        if isinstance(e["k"], dict) and "Op" in e["k"] and e["k"]["Op"][0] == "tuple.new" and all(map(self.simple, e["k"]["Op"][1])):
            return e["k"]["Op"][1][i]
        return self.op(t, "tuple.get", e, self.int(i), *([self.word(name)] if name else []))

    def slice(self, e, node):
        s = node.slice
        c = self.con(e)
        if c == "tuple":
            parts, places = self.types.find(e["t"]).args, []
            for x in (s.lower, s.upper, s.step):
                k = None if x is None else self.expr(x)["k"]
                places.append(k["Int"] if isinstance(k, dict) and "Int" in k else k)
            if all(isinstance(k, (int, type(None))) for k in places) and len(chosen := range(len(parts))[slice(*places)]) > 1:
                e = self.held(e, node)
                return self.op(self.new(node, "part", "tuple", [parts[i] for i in chosen]), "tuple.new", *(self.part(e, i) for i in chosen))
            self.as_list(e, node)
        if c not in ("list", "str"):
            raise Refused(node, f"a slice of {show(e['t'])}")
        step = 1
        if s.step is not None:
            k = self.expr(s.step)["k"]
            step = k.get("Int", 0) if isinstance(k, dict) else 0
            if step == 0:
                raise Refused(node, "a slice with a step that is not a constant")
        if c == "str":
            t = T("str")
            t.long = True
            e = self.long(e)
        else:
            t = e["t"]
        ends = [self.null() if x is None else self.whole(x) for x in (s.lower, s.upper)]
        kind = "list" if c == "list" else "str"
        if step == 1:
            if ends[0]["k"] == ends[1]["k"] == "Null":
                return self.op(t, "list.copy", e) if c == "list" else e
            return self.op(t, f"{kind}.slice", e, *ends)
        if step == -1 and ends[0]["k"] == ends[1]["k"] == "Null":
            return self.op(t, f"{kind}.backwards", e)
        if step > 1:
            return self.op(t, f"{kind}.slice_by", e, *ends, self.int(step))
        raise Refused(node, "a slice that goes backwards from a place")

    def e_Lambda(self, node):
        return self.lambda_(node, [self.new(node, a.arg) for a in node.args.args])

    def lambda_(self, node, params):
        if not isinstance(node, ast.Lambda):
            e = self.expr(node)
            if self.con(e) == "fn":
                ts = self.types.find(e["t"]).args
                for a, b in zip(ts, params):
                    self.types.unify(a, b, node)
            return e
        given = node.args.args
        saved = dict(self.scope)
        if node.args.defaults and len(given) - len(node.args.defaults) == len(params):
            # What it has from here as the value of a parameter that nobody gives.
            for a, d in zip(given[len(params):], node.args.defaults):
                self.scope[a.arg] = lambda e=self.held(self.expr(d), node): e
            given = given[:len(params)]
        if len(given) != len(params) or node.args.vararg or node.args.kwonlyargs:
            raise Refused(node, "a lambda with these parameters")
        if id(node) in self.function.scopes.kept:
            for n in {n.id for n in names(node)} & self.function.scopes.local:
                self.unchanged(n, node, self.function.node.body, node)
        ps = []
        for a, t in zip(given, params):
            name = f"{a.arg}#l{self.number_of(a)}"
            ps.append((name, t))
            self.scope[a.arg] = lambda name=name, t=t: self.local(name, t)
        t = self.new(node, "result")
        result, before = self.of_element(lambda: self.to(self.expr(node.body), t, node))
        self.scope = saved
        return self.function_core(ps, {**result, "t": t} if self.con(result) != "none" else result,
                                  self.new(node, "fn", "fn", [*(t for _, t in ps), t]), before)

    def number_of(self, node):
        return self.extra.setdefault(id(node), len(self.extra))

    # ---- what a loop or a comprehension walks

    def element(self, target, t):
        """Binds the names of `target` to an element of the type `t`; gives the element's own name."""
        n = self.number_of(target)
        if isinstance(target, ast.Name):
            name = f"{target.id}#c{n}"
            self.scope[target.id] = lambda: self.local(name, t)
            return name
        name = f"it#c{n}"
        self.bind_parts(target, lambda: self.local(name, t), t)
        return name

    def bind_parts(self, target, whole, t):
        parts = self.types.find(t)
        if parts.con is None:
            for n in targets(target):
                self.scope[n] = lambda n=n: self.unknown(target)
            return
        if parts.con == "list":
            for i, x in enumerate(target.elts):
                if not isinstance(x, ast.Name):
                    raise Refused(x, "this target")
                self.scope[x.id] = lambda i=i: self.op(parts.args[0], "list.at", whole(), self.int(i))
            return
        if (c := self.class_of(t)) and c.tuple:
            fields = self.data_fields(c)[0]
            if len(fields) != len(target.elts) or not all(isinstance(x, ast.Name) for x in target.elts):
                raise Refused(target, f"{show(t)} taken apart into {len(target.elts)}")
            for x, (n, _) in zip(target.elts, fields):
                self.scope[x.id] = lambda n=n: self.field(whole(), c.field(n), n)
            return
        if parts.con != "tuple" or len(parts.args) != len(target.elts):
            raise Refused(target, f"{show(t)} taken apart into {len(target.elts)}")
        for i, x in enumerate(target.elts):
            if isinstance(x, ast.Name):
                self.scope[x.id] = lambda i=i, x=x: self.part(whole(), i, x.id)
            elif isinstance(x, (ast.Tuple, ast.List)):
                self.bind_parts(x, lambda i=i: self.part(whole(), i), parts.args[i])
            else:
                raise Refused(x, "this target")

    def stream_type(self, node, item):
        return self.new(node, ("stream", id(item)), "stream", [item])

    def comprehended(self, node):
        """The elements of a comprehension, as a stream."""
        saved = dict(self.scope)
        parts = [node.key, node.value] if isinstance(node, ast.DictComp) else [node.elt]
        out = self.generated(node, node.generators, parts)
        self.scope = saved
        return out

    def generated(self, node, generators, parts):
        g, rest = generators[0], generators[1:]
        if g.is_async:
            raise Refused(node, "an asynchronous comprehension")
        s = self.iterate(g.iter)
        if isinstance(g.iter, ast.Call) and self.generator_of(g.iter) is None and self.endless(s):
            raise Refused(node, "a comprehension over what never ends")
        t = self.types.find(s["t"]).args[0]
        name = self.element(g.target, t)
        known = dict(self.narrowed)
        try:
            for c in g.ifs:
                test, before = self.of_element(lambda c=c: self.truth(c))
                s = self.op(s["t"], "stream.filter", s, self.function_core([(name, t)], test, before=before))
                self.narrow(c, True)
            return self.given(node, s, name, t, rest, parts)
        finally:
            self.narrowed = known

    def given(self, node, s, name, t, rest, parts):
        """What a comprehension makes of the elements `name` of `s`, or of the loops in it."""
        if rest:
            inner, before = self.of_element(lambda: self.generated(node, rest, parts))
            return self.op(inner["t"], "stream.flat_map", s, self.function_core([(name, t)], inner, before=before))
        if len(parts) == 2:
            return s, name, t
        item = self.new(parts[0], "given")

        def find():
            e = self.expr(parts[0])
            return e if e["k"] == {"Local": name} else self.again(self.to(e, item, parts[0]), item)
        e, before = self.of_element(find)
        if e["k"] == {"Local": name}:
            return s
        return self.op(self.stream_type(node, item), "stream.map", s, self.function_core([(name, t)], {**e, "t": item}, before=before))

    def collect(self, s, name, t, node):
        """A stream's elements in a new container."""
        item = self.types.find(s["t"]).args[0]
        into = {"into.list": "list", "into.set": "set"}[name]
        return self.op(t, "stream.collect", s, self.op(T("collector", [item, t]), name))

    def e_ListComp(self, node):
        t = self.container(node, "list", ["element"])
        if isinstance(node.elt, HINTED):
            self.hints[id(node.elt)] = self.types.find(t).args[0]
        s = self.comprehended(node)
        s = self.stream_of(s, self.types.find(t).args[0], node)
        return self.collect(s, "into.list", t, node)

    def stream_of(self, s, item, node):
        """The stream with elements of the type `item`."""
        own = self.types.find(s["t"]).args[0]
        if self.con(own) == "str" and self.con(item) in ("str", None):
            probe = self.local("it#m", own)
            made = self.to(probe, item, node)
            if made is not probe:
                fn = self.function_core([("it#m", own)], made)
                return self.op(self.stream_type(node, item), "stream.map", s, fn)
            return s
        self.types.unify(own, item, node)
        return s

    def e_SetComp(self, node):
        s = self.comprehended(node)
        t = self.container(node, "set", ["element"])
        s = self.stream_of(s, self.types.find(t).args[0], node)
        return self.collect(s, "into.set", t, node)

    def e_DictComp(self, node):
        if len(node.generators) != 1:
            return self.pairs_dict(node)
        saved = dict(self.scope)
        s, name, t = self.generated(node, node.generators, [node.key, node.value])
        out = self.container(node, "dict", ["key", "value"])
        self.types.find(out).plain = True
        key, value = self.types.find(out).args
        fns = []
        for part, x in ((node.key, key), (node.value, value)):
            e, before = self.of_element(lambda part=part, x=x: self.expr_for(part, x, part))
            fns.append(self.function_core([(name, t)], {**e, "t": x}, before=before))
        self.scope = saved
        return self.op(out, "stream.collect", s, self.op(T("collector", [t, out]), "into.linked_map", *fns))

    def pairs_dict(self, node):
        """A dict comprehension with several loops, by way of its pairs."""
        saved = dict(self.scope)
        pair = self.made(node, "pair", lambda: ast.Tuple([node.key, node.value], ast.Load()))
        s = self.generated(node, node.generators, [pair])
        self.scope = saved
        t = self.types.find(s["t"]).args[0]
        out = self.container(node, "dict", ["key", "value"])
        self.types.find(out).plain = True
        if self.con(t) != "tuple":
            return self.unknown(node)
        fns = []
        for i, x in enumerate(self.types.find(out).args):
            p = f"it#d{self.number_of(node)}"
            fns.append(self.function_core([(p, t)], self.to(self.part(self.local(p, t), i), x, node)))
        return self.op(out, "stream.collect", s, self.op(T("collector", [t, out]), "into.linked_map", *fns))

    def e_GeneratorExp(self, node):
        """A generator that goes somewhere as a value: the list of what it gives."""
        t = self.container(node, "list", ["element"])
        self.types.any_list(self.types.find(t))
        return self.collect(self.stream_of(self.comprehended(node), self.types.find(t).args[0], node), "into.list", t, node)

    def generator_of(self, node):
        """The program's generator that a call runs."""
        if not isinstance(node, ast.Call):
            return None
        f = node.func
        g = None
        if isinstance(f, ast.Name) and getattr(f, "web", f.id) not in self.scope:
            g = self.inner_function(f.id) or self.d.functions.get(f.id)
        elif isinstance(f, ast.Attribute) and not self.d.library(f):
            c = self.class_of(self.solid(self.expr(f.value)))
            g = c and c.method(f.attr)
        return g if g is not None and getattr(g.node, "generator", False) else None

    def endless(self, s):
        c = self.class_of(s)
        return c is not None and c.method("__next__") is not None

    def iterate(self, node):
        """What `node` gives one after the other, as a stream."""
        self.at(node)
        if isinstance(node, (ast.GeneratorExp, ast.ListComp)):
            s = self.comprehended(node)
            return s
        if isinstance(node, ast.Call) and isinstance(node.func, ast.Name) and self.is_builtin(node.func):
            how = getattr(self, "s_" + node.func.id, None)
            if how:
                return how(node)
        if isinstance(node, ast.Call) and isinstance(node.func, ast.Attribute) and not node.args \
                and node.func.attr in ("items", "keys", "values"):
            m = self.solid(self.expr(node.func.value))
            if self.con(m) == "dict":
                return self.view(m, node.func.attr, node)
        if self.is_argv(node) and (s := self.argv_part(node)):
            return s
        if isinstance(node, ast.Call) and (library := self.d.library(node.func)):
            s = self.library_stream(library, node)
            if s is not None:
                return s
        if isinstance(node, ast.Name) and node.id in self.d.classes and self.d.classes[node.id].kind == "enum":
            c = self.d.classes[node.id]
            item = self.class_type(c)
            return self.op(self.stream_type(node, item), "stream", self.op(T("list", [item]), "enum.values"))
        if isinstance(node, (ast.Tuple, ast.List)) and node.elts:
            t = self.new(node, "walked", "list", [self.new(node, "item")])
            items = self.elements(node.elts, t)
            item = self.types.find(t).args[0]
            return self.op(self.stream_type(node, item), "stream", self.op(t, "list.with", *items))
        return self.walk(self.solid(self.expr(node)), node)

    def elements_of_tuple(self, e, node):
        """The parts of a tuple as a list."""
        t = self.new(node, "parts", "list", [self.new(node, "part of all")])
        return self.to(e, t, node)

    def view(self, m, name, node):
        key, value = self.types.find(m["t"]).args
        if name == "items":
            item = self.new(node, "entry", "tuple", [key, value])
            return self.op(self.stream_type(node, item), "stream", self.op(T("set", [item]), "map.entries", m))
        item = key if name == "keys" else value
        return self.op(self.stream_type(node, item), "stream", self.op(T("list", [item]), f"map.{name}", m))

    def walk(self, e, node):
        c = self.con(e)
        if c is None:
            self.unknown(node)
            return self.op(self.stream_type(node, self.new(node, "unknown item")), "stream", e)
        if c == "dict":
            return self.view(e, "keys", node)
        if c == "str":
            item = self.new(node, "char", "str")
            self.types.find(item).single = True
            return self.op(self.stream_type(node, item), "stream", self.op(T("list", [item]), "str.chars", self.long(e)))
        if c in ("list", "set", "deque"):
            return self.op(self.stream_type(node, self.types.find(e["t"]).args[0]), "stream", e)
        if c == "stream":
            return e
        if c == "tuple":
            return self.walk(self.elements_of_tuple(e, node), node)
        if c == "file":
            return self.file_lines(e, node)
        cls = self.class_of(e)
        if cls and cls.method("__iter__"):
            m = cls.method("__iter__")
            made = self.invoke(e, m, [], node)
            if self.class_of(made) is not cls:
                return self.walk(made, node)
        if cls and (m := cls.method("__next__")):
            if not m.stops:
                return e
            e = self.held(e, node)
            made = self.invoke(e, m, [], node)
            if self.con(made) != "opt":
                return self.op(self.stream_type(node, self.new(node, "unknown item")), "stream", self.unknown(node))
            return self.op(self.stream_type(node, self.types.arg(made["t"])), "stream.until_none", self.function_core([], made))
        if cls and cls.method("__len__") and cls.method("__getitem__") and not cls.method("__iter__"):
            i = f"it#g{self.number_of(node)}"
            m = cls.method("__getitem__")
            made = self.function_core([(i, INT)], self.invoke(e, m, [self.local(i, INT)], node))
            s = self.op(self.stream_type(node, INT), "stream.range", self.int(0), self.invoke(e, cls.method("__len__"), [], node))
            return self.op(self.stream_type(node, m.ret), "stream.map", s, made)
        raise Refused(node, f"a loop over {show(e['t'])}")

    # ---- statements

    def block(self, body):
        out = []
        known = dict(self.narrowed)
        for s in body:
            out += self.statement(s)
        self.narrowed = known
        return out

    def stmt(self, k):
        return {"l": self.line, "k": k}

    def statement(self, s):
        self.at(s)
        how = getattr(self, "s_" + type(s).__name__, None)
        if how is None:
            raise Refused(s, WORDS.get(type(s).__name__, f"the statement {type(s).__name__}"))
        outer, self.pre = self.pre, []
        scopes = self.function.scopes
        declared = []
        for name, web in scopes.before.get(id(s), []):
            t = self.variable(web)
            declared.append(self.stmt({"Let": {"name": web, "ty": t, "init": None}}))
        out = how(s)
        out = declared + self.pre + out
        self.pre = outer
        return out

    def variable(self, web, t=None):
        t = t or self.types.new((self.function.uid, "local", web))
        self.scope[web] = lambda: self.local(web, t)
        return t

    def s_Expr(self, s):
        if isinstance(s.value, ast.Constant):
            return []
        e = self.effect(s.value)
        return [] if e is None else e if isinstance(e, list) else [self.stmt({"Expr": e})]

    def s_Pass(self, s):
        return []

    def s_Global(self, s):
        return []

    def s_Nonlocal(self, s):
        return []

    def s_Import(self, s):
        self.d.imported(s)
        return []

    s_ImportFrom = s_Import

    def s_FunctionDef(self, s):
        """A function inside of this one: it gets what it has from here with every call."""
        if s.decorator_list:
            raise Refused(s, f"the decorator {ast.unparse(s.decorator_list[0])}")
        self.declare_inner(s)
        return []

    def declare_inner(self, s):
        if s.name in self.function.inner:
            return
        g = self.function.inner[s.name] = Function(s, None, "static", (), self.function)
        g.class_from = self.function.cls or getattr(self.function, "class_from", None)

    def capture(self, g):
        """Finds what `g` has from the function around it, by way of others beside it as well."""
        f = g.outer
        here = f.scopes.local | {n.split("#")[0] for n in f.captures}
        seen, todo, found = set(), [g], {}
        while todo:
            h = todo.pop()
            if h in seen:
                continue
            seen.add(h)
            for n in names(h.node):
                if n.id in here:
                    found.setdefault(getattr(n, "web", n.id), None)
                elif n.id in f.inner:
                    todo.append(f.inner[n.id])
                elif f.outer and n.id in f.outer.inner:
                    found.update({k: None for k in f.outer.inner[n.id].captures})
        first = parameters(f.node)[:1] if f.kind == "instance" else []
        for name in sorted(found, key=lambda x: (x not in first, x)):
            g.captures[name] = self.types.new((g.uid, "from around", name))

    def s_Assign(self, s):
        if len(s.targets) > 1:
            if any(isinstance(t, (ast.Tuple, ast.List)) for t in s.targets):
                raise Refused(s, "an assignment to several targets, some of them tuples")
            first = self.expr_in(s.targets[0], s.value)
            if isinstance(s.value, ast.Constant):
                return [x for t in s.targets for x in self.store(t, self.expr(s.value), s)]
            e = self.held(first, s)
            return [x for t in s.targets for x in self.store(t, e, s)]
        target = s.targets[0]
        if isinstance(target, (ast.Tuple, ast.List)):
            return self.unpack(target, s)
        return self.store(target, self.expr_in(target, s.value), s)

    def expr_in(self, target, value):
        """The value that goes into `target`: a container that is written there is of its type."""
        if isinstance(value, HINTED):
            if isinstance(target, ast.Name):
                self.hints[id(value)] = self.types.new((self.function.uid, "local", getattr(target, "web", target.id)))
            elif isinstance(target, ast.Attribute) and isinstance(target.value, ast.Name):
                place = ast.copy_location(ast.Attribute(target.value, target.attr, ast.Load()), target)
                self.hints[id(value)] = self.expr(place)["t"]
        return self.expr(value)

    def store(self, target, e, s):
        """`target = e`."""
        if isinstance(target, ast.Name):
            web = getattr(target, "web", target.id)
            if target.id in self.d.globals and web not in self.scope:
                place = self.core(self.d.globals[target.id], {"Static": self.home(target.id)})
                return [self.assign(place, self.to(e, place["t"], s))]
            if target.id in self.function.scopes.lets.get(id(s), ()):
                t = self.types.new((self.function.uid, "local", web))
                e = self.to(e, t, s)
                self.variable(web)
                return [self.stmt({"Let": {"name": web, "ty": t, "init": self.typed(e, t)}})]
            if web not in self.scope:
                raise Refused(target, f"the name {target.id}")
            place = self.scope[web]()
            if not (isinstance(place["k"], dict) and "Local" in place["k"]):
                raise Refused(target, "a new value for a name that a loop gives its value")
            return [self.assign(place, self.typed(self.to(e, place["t"], s), place["t"]))]
        if isinstance(target, ast.Attribute):
            of = self.solid(self.expr(target.value)) if not isinstance(target.value, ast.Name) or target.value.id not in self.d.classes else None
            c = self.class_of(of) if of is not None else None
            if c and (setter := next((k.setters[target.attr] for k in c.lineage() if target.attr in k.setters), None)):
                setter = self.d.ready(setter)
                return [self.stmt({"Expr": self.invoke(of, setter, [self.to(e, setter.params[0][1], s)], s)})]
            if c and c.tuple:
                raise Refused(target, f"an assignment to {ast.unparse(target)}")
            place = self.expr(ast.copy_location(ast.Attribute(target.value, target.attr, ast.Load()), target))
            if self.con(place) is None and place["k"] == "Null":
                return [self.stmt({"Expr": e})]
            if not (isinstance(place["k"], dict) and ({"Field", "Static"} & set(place["k"]))):
                raise Refused(target, f"an assignment to {ast.unparse(target)}")
            return [self.assign(place, self.typed(self.to(e, place["t"], s), place["t"]))]
        if isinstance(target, ast.Subscript):
            return [self.stmt({"Expr": self.put(target, e, s)})]
        raise Refused(target, f"an assignment to {ast.unparse(target)}")

    def typed(self, e, t):
        """`e` with the type of its place, which can say more."""
        return e

    def put(self, target, e, s):
        of = self.solid(self.expr(target.value))
        c = self.con(of)
        if isinstance(target.slice, ast.Slice):
            return self.put_slice(target, of, e, s)
        if c is None:
            return self.unknown(target.value)
        if c in ("list", "deque"):
            item = self.types.find(of["t"]).args[0]
            return self.op(NONE, "list.put", of, self.whole(target.slice), self.to(e, item, s))
        if c == "dict":
            key, value = self.types.find(of["t"]).args
            return self.op(NONE, "map.put", of, self.expr_for(target.slice, key, s), self.to(e, value, s))
        cls = self.class_of(of)
        if cls and cls.method("__setitem__"):
            m = self.d.ready(cls.method("__setitem__"))
            return self.invoke(of, m, [self.expr_for(target.slice, m.params[0][1], s), self.to(e, m.params[1][1], s)], s)
        raise Refused(target, f"an assignment to an element of {show(of['t'])}")

    def put_slice(self, target, of, e, s):
        part = target.slice
        if self.con(of) != "list" or part.step is not None or self.con(e) not in ("list", None):
            raise Refused(target, "an assignment to this slice")
        self.types.unify(e["t"], of["t"], s)
        ends = [self.null() if x is None else self.whole(x) for x in (part.lower, part.upper)]
        if ends[0]["k"] == ends[1]["k"] == "Null":
            e = self.held(e, s)
            self.pre.append(self.stmt({"Expr": self.op(NONE, "clear", of)}))
            return self.op(BOOL, "add_all", of, e)
        raise Refused(target, "an assignment to a part of a list")

    def assign(self, place, value):
        return self.stmt({"Expr": self.core(place["t"], {"Assign": {"target": place, "value": value}})})

    def temporary(self, base, e, node=None):
        if self.fixed:
            if self.con(e) is None:
                return e
            raise Refused(node, "a value that is computed here and used twice; put it in a variable")
        name = self.fresh(base)
        t = e["t"]
        self.pre.append(self.stmt({"Let": {"name": name, "ty": t, "init": e}}))
        return self.local(name, t)

    def unpack(self, target, s):
        """`a, b = ...`."""
        given = s.value
        star = next((i for i, t in enumerate(target.elts) if isinstance(t, ast.Starred)), None)
        if isinstance(given, (ast.Tuple, ast.List)) and star is None and not any(isinstance(x, ast.Starred) for x in given.elts):
            if len(given.elts) != len(target.elts):
                raise Refused(s, "an assignment with more or fewer values than targets")
            swapped = self.swap(target.elts, given.elts, s)
            if swapped is not None:
                return swapped
            if all(isinstance(t, (ast.Name, ast.Attribute, ast.Subscript)) for t in target.elts):
                return self.assign_all(list(zip(target.elts, given.elts)), s)
        e = self.solid(self.expr(given))
        if self.con(e) == "stream":
            e = self.collect(e, "into.list", self.new(given, "all", "list", [self.item(e)]), given)
        return self.unpack_value(target, e, s)

    def unpack_value(self, target, e, s):
        star = next((i for i, t in enumerate(target.elts) if isinstance(t, ast.Starred)), None)
        c = self.con(e)
        if c is None:
            for n in targets(target):
                if n in self.function.scopes.lets.get(id(s), ()):
                    self.variable(self.web_of(target, n))
            self.unknown(s.value)
            return []
        n = len(target.elts)
        parts = []
        if c in ("list", "str") and star is not None:
            e = self.held(e, s)
            few = self.binary("Lt", self.op(INT, "len" if c == "list" else "str.len", e), self.int(n - 1))
            self.pre.append(self.stmt({"If": {"c": few, "t": [self.raising(
                "ValueError", self.word(f"not enough values to unpack (expected at least {n - 1})"))], "e": []}}))
            for i in range(n):
                if i == star:
                    end = self.int(i + 1 - n) if i + 1 < n else self.null()
                    made = self.op(self.new(s, "rest", "list", [self.item(e)]), "list.slice", e, self.int(i), end) if c == "list" else None
                    if made is None:
                        raise Refused(s, "a * that takes a part of a text")
                    parts.append(made)
                else:
                    at = self.int(i if i < star else i - n)
                    parts.append(self.op(self.item(e), "list.at", e, at) if c == "list" else self.op(self.single_type(), "str.at", e, at))
        else:
            parts = self.taken_apart(e, n, s, star, [t.id if isinstance(t, ast.Name) else None for t in target.elts])
        out = []
        for t, v in zip(target.elts, parts):
            t = t.value if isinstance(t, ast.Starred) else t
            if isinstance(t, ast.Name) and t.id == "_" and self.simple(v) and "_" not in self.read_names():
                continue
            out += self.unpack_value(t, v, s) if isinstance(t, (ast.Tuple, ast.List)) else self.store(t, v, s)
        return out

    def read_names(self):
        node = self.function.node
        return self.extra.setdefault(("read", id(node)), {n.id for n in names(node) if isinstance(n.ctx, ast.Load)})

    def taken_apart(self, e, n, node, star=None, called=()):
        """The `n` parts of a value that the program takes apart."""
        c = self.con(e)
        if c == "tuple" or (cls := self.class_of(e)) and cls.tuple:
            size = len(self.types.find(e["t"]).args) if c == "tuple" else len(self.data_fields(cls)[0])
            if star is None and size != n or size < n - 1:
                raise Refused(node, f"{show(e['t'])} taken apart into {n}")
            if not self.simple(e):
                e = self.temporary("parts", e, node)
            if c != "tuple":
                parts = [self.field(e, cls.field(f), f) for f, _ in self.data_fields(cls)[0]]
            else:
                parts = [self.part(e, i, called[i] if star is None and called else None) for i in range(size)]
            if star is None:
                return parts
            many = size - n + 1
            rest = self.new(node, "rest", "list", [self.new(node, "rest item")])
            item = self.types.find(rest).args[0]
            middle = [self.to(x, item, node) for x in parts[star:star + many]]
            return [*parts[:star], self.op(rest, "list.with", *middle) if middle else self.op(rest, "list.new"), *parts[star + many:]]
        if c in ("list", "str"):
            if not self.simple(e):
                e = self.temporary("parts", e, node)
            test = self.binary("Ne", self.op(INT, "len" if c == "list" else "str.len", e), self.int(n))
            self.pre.append(self.stmt({"If": {"c": test, "t": [self.raising(
                "ValueError", self.word(f"not {n} values to unpack"))], "e": []}}))
            if c == "str":
                return [self.op(self.single_type(), "str.at", e, self.int(i)) for i in range(n)]
            return [self.op(self.types.find(e["t"]).args[0], "list.at", e, self.int(i)) for i in range(n)]
        raise Refused(node, f"{show(e['t'])} taken apart")

    def single_type(self):
        t = T("str")
        t.single = True
        return t

    def assign_all(self, pairs, s):
        """Assignments that all read what was there before the first of them."""
        plain = all(isinstance(t, ast.Name) for t, _ in pairs)
        pure = not any(isinstance(n, (ast.Call, *COMPREHENSIONS)) for _, v in pairs for n in ast.walk(v))
        if plain and not pure:
            written = {t.id for t, _ in pairs}
            pure = not any(written & reads(v) for _, v in pairs)
            if pure:
                return [x for t, v in pairs for x in self.store(t, self.expr(v), s)]
        if not (plain and pure):
            held = [(t, v if isinstance(v, ast.Constant) else self.temporary("value", self.expr_in(t, v), v)) for t, v in pairs]
            return [x for t, v in held for x in self.store(t, self.expr(v) if isinstance(v, ast.AST) else v, s)]
        out, held = [], []
        while pairs:
            free = next((p for p in pairs if not any(p[0].id in reads(v) for q, v in pairs if q is not p[0])), None)
            if free is None:
                t, v = pairs.pop()
                e = self.expr(v)
                name = self.fresh(t.id)
                out.append(self.stmt({"Let": {"name": name, "ty": e["t"], "init": e}}))
                held.append((t, self.local(name, e["t"])))
                continue
            pairs.remove(free)
            out += self.store(free[0], self.expr(free[1]), s)
        return out + [x for t, e in held for x in self.store(t, e, s)]

    def swap(self, to, given, s):
        """`xs[i], xs[j] = xs[j], xs[i]`."""
        if len(to) != 2 or not all(isinstance(x, ast.Subscript) for x in to):
            return None
        same = [ast.dump(ast.parse(ast.unparse(x)).body[0]) for x in (*to, *given)]
        if same[0] != same[3] or same[1] != same[2] or ast.unparse(to[0].value) != ast.unparse(to[1].value):
            return None
        of = self.solid(self.expr(to[0].value))
        if self.con(of) != "list" or isinstance(to[0].slice, ast.Slice):
            return None
        i, j = self.whole(to[0].slice), self.whole(to[1].slice)
        if not (self.simple(of) and self.simple(i) and self.simple(j)):
            return None
        return [self.stmt({"Expr": self.op(NONE, "list.swap_at", of, i, j)})]

    def s_AnnAssign(self, s):
        if not isinstance(s.target, ast.Name):
            return [] if s.value is None else self.store(s.target, self.expr_in(s.target, s.value), s)
        web = getattr(s.target, "web", s.target.id)
        key = (self.function.uid, "local", web)
        t = self.types.new(key)
        self.types.unify(t, self.d.annotation(s.annotation, (key, "said")), s)
        if s.value is None:
            return []
        return self.store(s.target, self.expr_in(s.target, s.value), s)

    def s_AugAssign(self, s):
        t = s.target
        load = ast.copy_location(
            ast.Name(t.id, ast.Load()) if isinstance(t, ast.Name)
            else ast.Attribute(t.value, t.attr, ast.Load()) if isinstance(t, ast.Attribute)
            else ast.Subscript(t.value, t.slice, ast.Load()), t)
        if hasattr(t, "web"):
            load.web = t.web
        if isinstance(t, ast.Subscript) and not isinstance(t.slice, (ast.Name, ast.Constant)) \
                and any(isinstance(n, ast.Call) for n in ast.walk(t)):
            raise Refused(s, "an operation on an element whose place is computed by a call; put it in a variable")
        place = self.found_first(self.expr(load), t)
        value = self.expr(s.value)
        c = self.con(place)
        if c is None:
            return [self.stmt({"Expr": self.unknown(s.value)})] if self.last else []
        if c == "list" and isinstance(s.op, ast.Add):
            return self.extend(place, s.value, s)
        if c == "set" and isinstance(s.op, (ast.BitOr, ast.Sub, ast.BitAnd)):
            name = {ast.BitOr: "add_all", ast.Sub: "remove_all", ast.BitAnd: "retain_all"}[type(s.op)]
            self.types.unify(place["t"], value["t"], s)
            return [self.stmt({"Expr": self.op(BOOL, name, place, value)})]
        made = self.arithmetic(s.op, place, value, s)
        if c == "opt" or self.con(made) != c:
            return self.store_again(t, made, s)
        k = made["k"]
        inplace = isinstance(k, dict) and "Binary" in k and k["Binary"]["op"] in ("Add", "Sub", "Mul", "And", "Or", "Xor")
        if inplace and isinstance(place["k"], dict) and {"Local", "Field", "Static"} & set(place["k"]):
            return [self.stmt({"Expr": self.core(place["t"], {"Update": {
                "target": place, "op": k["Binary"]["op"], "value": k["Binary"]["r"], "at": place["t"], "post": False}})})]
        return self.store_again(t, made, s)

    def store_again(self, target, made, s):
        out = self.store(target, made, s)
        for step in out:
            assign = step["k"].get("Expr", {}).get("k") if isinstance(step["k"], dict) else None
            if isinstance(assign, dict) and "Assign" in assign:
                self.found_first(assign["Assign"]["target"], target)
        return out

    def found_first(self, place, target):
        """The place of an operation like `f().count += 1`, whose object is found once, and before the rest."""
        k = place["k"]
        if isinstance(target, ast.Attribute) and isinstance(k, dict) and "Field" in k \
                and any(isinstance(n, ast.Call) for n in ast.walk(target)):
            of = k["Field"]
            of["obj"] = self.op(of["obj"]["t"], "found.first", of["obj"])
        return place

    def s_If(self, s):
        c = self.truth(s.test)
        known = dict(self.narrowed)
        self.narrow(s.test, True)
        t = self.block(s.body)
        self.narrowed = dict(known)
        self.narrow(s.test, False)
        e = self.block(s.orelse)
        self.narrowed = known
        if s.body and isinstance(s.body[-1], (ast.Return, ast.Raise, ast.Continue, ast.Break)):
            self.narrow(s.test, False)
        return [{"l": s.lineno, "k": {"If": {"c": c, "t": t, "e": e}}}]

    def s_While(self, s):
        always = isinstance(s.test, ast.Constant) and bool(s.test.value)
        cond, before = (None, []) if always else self.of_element(lambda: self.truth(s.test))
        first = []
        if before:
            if s.orelse:
                raise Refused(s, "a condition that needs steps of its own, in a loop with an else")
            first = [*before, self.stmt({"If": {"c": self.negate(cond), "t": [self.stmt({"Break": None})], "e": []}})]
            cond = None
        label, body = self.looped(s)
        known = dict(self.narrowed)
        self.narrow(s.test, True)
        inner = body(first)
        self.narrowed = known
        loop = {"l": s.lineno, "k": {"Loop": {"label": None, "cond": cond, "update": [], "body": inner, "after": False}}}
        return self.otherwise(s, label, [loop])

    def looped(self, s):
        """How the body of a loop is written: a `break` skips the loop's `else`."""
        label = f"found{self.number_of(s)}" if s.orelse else None

        def body(first=()):
            outer, self.escape = getattr(self, "escape", None), label
            out = list(first) + self.block(s.body)
            self.escape = outer
            return out
        return label, body

    def otherwise(self, s, label, loop):
        if label is None:
            return loop
        return [self.stmt({"Labeled": {"label": label, "body": loop + self.block(s.orelse)}})]

    def s_Break(self, s):
        return [self.stmt({"Break": getattr(self, "escape", None)})]

    def s_Continue(self, s):
        return [self.stmt({"Continue": None})]

    def steady(self, node, body):
        """Whether the value of `node` stays the same while `body` runs."""
        if node is None or isinstance(node, ast.Constant):
            return True
        stored = {n.id for s in body for n in ast.walk(s) if isinstance(n, ast.Name) and isinstance(n.ctx, ast.Store)}
        if isinstance(node, ast.Name):
            return node.id not in stored and (getattr(node, "web", node.id) in self.scope)
        if isinstance(node, ast.BinOp) and isinstance(node.op, (ast.Add, ast.Sub, ast.Mult)):
            return self.steady(node.left, body) and self.steady(node.right, body)
        if isinstance(node, ast.Call) and isinstance(node.func, ast.Name) and node.func.id == "len" and len(node.args) == 1:
            of = node.args[0]
            if not isinstance(of, ast.Name) or of.id in stored:
                return False
            if self.con(self.expr(of)) == "str":
                return True
            # Everything that is done with the list in the loop reads or sets an element.
            uses = sum(isinstance(n, ast.Name) and n.id == of.id for s in body for n in ast.walk(s))
            mild = sum(isinstance(n, ast.Subscript) and isinstance(n.value, ast.Name) and n.value.id == of.id
                       or isinstance(n, ast.Call) and isinstance(n.func, ast.Name) and n.func.id == "len"
                       and isinstance(n.args[0], ast.Name) and n.args[0].id == of.id for s in body for n in ast.walk(s))
            return uses == mild
        return False

    def s_For(self, s):
        scopes = self.function.scopes
        own = scopes.loops.get(id(s), set())
        label, body = self.looped(s)
        if self.is_range(s.iter) and isinstance(s.target, ast.Name) and isinstance(self.range(s.iter)[2], int):
            return self.otherwise(s, label, self.counted(s, own, body))
        over = self.iterate(s.iter)
        if self.endless(over):
            return self.otherwise(s, label, self.stepped(s, over, own, body))
        if isinstance(over["k"], dict) and "Op" in over["k"] and over["k"]["Op"][0] == "stream.until_none":
            return self.otherwise(s, label, self.until_none(s, over["k"]["Op"][1][0]["k"]["Lambda"]["body"][0]["k"]["Return"], own, body))
        self.as_if_lazy(s)
        if self.changed_inside(s):
            raise Refused(s, "a loop over something that its body changes; go through a copy, list(..)")
        t = self.types.find(over["t"]).args[0]
        over = self.bare(over)
        first = []
        saved = dict(self.scope)
        if isinstance(s.target, ast.Name):
            web = getattr(s.target, "web", s.target.id)
            if s.target.id in own:
                name = web
                self.variable(web, t)
            else:
                name = f"{s.target.id}#e{self.number_of(s)}"
                place = self.scope[web]()
                first.append(self.assign(place, self.to(self.local(name, t), place["t"], s)))
        else:
            name = f"it#e{self.number_of(s)}"
            first = self.take_apart(s.target, lambda: self.local(name, t), t, own)
        inner = body(first)
        self.scope = {**self.scope, **saved}
        each = {"l": s.lineno, "k": {"Each": {"label": None, "name": name, "ty": t, "over": over, "body": inner}}}
        return self.otherwise(s, label, [each])

    def stepped(self, s, over, own, body):
        """A loop over an object that gives one value after the other and never ends."""
        over = self.held(over, s)
        cls = self.class_of(over)
        e = self.invoke(over, cls.method("__next__"), [], s)
        name = f"it#e{self.number_of(s)}"
        saved = dict(self.scope)
        t = e["t"]
        if isinstance(s.target, ast.Name) and s.target.id in own:
            name = getattr(s.target, "web", s.target.id)
            self.variable(name, t)
            first = []
        elif isinstance(s.target, ast.Name):
            place = self.scope[getattr(s.target, "web", s.target.id)]()
            first = [self.assign(place, self.to(self.local(name, t), place["t"], s))]
        else:
            first = self.take_apart(s.target, lambda: self.local(name, t), t, own)
        inner = body([self.stmt({"Let": {"name": name, "ty": t, "init": e}}), *first])
        self.scope = {**self.scope, **saved}
        return [{"l": s.lineno, "k": {"Loop": {"label": None, "cond": None, "update": [], "body": inner, "after": False}}}]

    def until_none(self, s, e, own, body):
        """A loop over an object that gives one value after the other until it has none."""
        name = f"{s.target.id if isinstance(s.target, ast.Name) else 'next'}#e{self.number_of(s)}"
        saved = dict(self.scope)
        here = self.local(name, e["t"])
        cond = self.binary("Ne", self.core(e["t"], {"Assign": {"target": here, "value": e}}), self.core(e["t"], "Null"))
        t = self.types.arg(e["t"])
        if isinstance(s.target, ast.Name) and s.target.id in own:
            web = getattr(s.target, "web", s.target.id)
            if any(n.id == s.target.id and isinstance(n.ctx, ast.Store) for b in s.body for n in names(b)):
                self.variable(web, t)
                first = [self.stmt({"Let": {"name": web, "ty": t, "init": self.present(here)}})]
            else:
                self.scope[web] = lambda: self.present(here)
                first = []
        elif isinstance(s.target, ast.Name):
            place = self.scope[getattr(s.target, "web", s.target.id)]()
            first = [self.assign(place, self.to(self.present(here), place["t"], s))]
        else:
            first = self.take_apart(s.target, lambda: self.present(here), t, own)
        inner = body(first)
        self.scope = {**self.scope, **saved}
        return [self.stmt({"Let": {"name": name, "ty": e["t"], "init": None}}),
                {"l": s.lineno, "k": {"Loop": {"label": None, "cond": cond, "update": [], "body": inner, "after": False}}}]

    def as_if_lazy(self, s):
        """A generator makes all of its values before the loop begins. Refuses a loop that could tell."""
        g = self.generator_of(s.iter)
        if g is None or not g.node.effects:
            return
        def told(n):
            return isinstance(n, (ast.Call, ast.Break, ast.Return)) or isinstance(n, (ast.Attribute, ast.Subscript)) and isinstance(n.ctx, ast.Store)
        if any(told(n) for b in s.body for n in ast.walk(b)):
            what = {"raises": "can fail", "prints": "writes or reads", "changes": "changes what others see"}[sorted(g.node.effects)[0]]
            raise Refused(s, f"a loop over the generator {g.name}, which {what} between two of its values; go through list(..)")

    def take_apart(self, target, whole, t, own):
        parts = self.types.find(t)
        if parts.con is None:
            for n in targets(target):
                if n in own:
                    self.variable(self.web_of(target, n))
            return []
        if parts.con == "list" or (c := self.class_of(t)) and c.tuple:
            called = [x.id if isinstance(x, ast.Name) else None for x in target.elts]
            outer, self.pre = self.pre, []
            made = self.taken_apart(whole(), len(target.elts), target, None, called)
            out, self.pre = self.pre, outer
            for x, e in zip(target.elts, made):
                if not isinstance(x, ast.Name):
                    raise Refused(x, "this target of a loop")
                if x.id in own and x.id != "_":
                    self.variable(getattr(x, "web", x.id), e["t"])
                    out.append(self.stmt({"Let": {"name": getattr(x, "web", x.id), "ty": e["t"], "init": e}}))
                elif x.id not in own:
                    place = self.scope[getattr(x, "web", x.id)]()
                    out.append(self.assign(place, self.to(e, place["t"], x)))
            return out
        if parts.con != "tuple" or len(parts.args) != len(target.elts):
            raise Refused(target, f"{show(t)} taken apart into {len(target.elts)}")
        out = []
        for i, x in enumerate(target.elts):
            if isinstance(x, (ast.Tuple, ast.List)):
                out += self.take_apart(x, lambda i=i: self.part(whole(), i), parts.args[i], own)
                continue
            if not isinstance(x, ast.Name):
                raise Refused(x, "this target of a loop")
            web = getattr(x, "web", x.id)
            e = self.part(whole(), i, x.id)
            if x.id in own:
                if x.id == "_":
                    continue
                self.variable(web, parts.args[i])
                out.append(self.stmt({"Let": {"name": web, "ty": parts.args[i], "init": e}}))
            else:
                place = self.scope[web]()
                out.append(self.assign(place, self.to(e, place["t"], x)))
        return out

    @staticmethod
    def web_of(target, name):
        return next(getattr(n, "web", n.id) for n in ast.walk(target) if isinstance(n, ast.Name) and n.id == name)

    @staticmethod
    def bare(s):
        """A stream that is only a container's: a loop walks the container itself."""
        k = s["k"]
        if isinstance(k, dict) and "Op" in k and k["Op"][0] == "stream":
            return k["Op"][1][0]
        return s

    def changed_inside(self, s):
        """Whether the body adds to or removes from the container that the loop walks."""
        of = s.iter
        if isinstance(of, ast.Call) and isinstance(of.func, ast.Attribute) and of.func.attr in ("items", "keys", "values"):
            of = of.func.value
        elif isinstance(of, ast.Call) and isinstance(of.func, ast.Name) and of.func.id in ("enumerate", "zip", "reversed"):
            of = of.args[0] if of.args else of
        if not isinstance(of, (ast.Name, ast.Attribute)):
            return False
        text = ast.unparse(of)
        for b in s.body:
            for n in ast.walk(b):
                if isinstance(n, ast.Call) and isinstance(n.func, ast.Attribute) and ast.unparse(n.func.value) == text \
                        and n.func.attr in ("append", "pop", "remove", "insert", "extend", "clear", "add", "discard",
                                            "update", "appendleft", "popleft", "sort", "reverse"):
                    return True
                if isinstance(n, ast.Delete) and any(isinstance(t, ast.Subscript) and ast.unparse(t.value) == text
                                                     for t in n.targets):
                    return True
        return False

    def is_range(self, node):
        return isinstance(node, ast.Call) and isinstance(node.func, ast.Name) and node.func.id == "range" \
            and self.is_builtin(node.func)

    def range(self, node):
        """The start, the end and the step of a `range`; the step is a number where it is a constant."""
        args = node.args
        if node.keywords or not 1 <= len(args) <= 3:
            raise Refused(node, "this range")
        step = 1
        if len(args) == 3:
            step = self.whole(args[2])
            if isinstance(step["k"], dict) and "Int" in step["k"]:
                step = step["k"]["Int"]
                if step == 0:
                    raise Refused(node, "a range with the step 0")
        low = self.int(0) if len(args) == 1 else self.whole(args[0])
        high = self.whole(args[0] if len(args) == 1 else args[1])
        return low, high, step

    @staticmethod
    def last_within(end, step):
        """The last number that the range can reach, where its end is written as the one after that."""
        if isinstance(end, ast.BinOp) and isinstance(end.op, ast.Add if step > 0 else ast.Sub) \
                and isinstance(end.right, ast.Constant) and end.right.value == 1:
            return end.left
        if step < 0 and ast.unparse(end) == "-1":
            return ast.copy_location(ast.Constant(0), end)
        return None

    def counted(self, s, own, body):
        low, high, step = self.range(s.iter)
        web = getattr(s.target, "web", s.target.id)
        stored = any(isinstance(n, ast.Name) and isinstance(n.ctx, ast.Store) and n.id == s.target.id
                     for b in s.body for n in ast.walk(b))
        last = s.iter.args[0 if len(s.iter.args) == 1 else 1]
        # `range(1, n + 1)` goes up to n.
        within = self.last_within(last, step)
        if within is not None:
            last, high = within, self.whole(within)
        if not self.steady(last, s.body):
            high = self.temporary("end", high)
        first = []
        saved = dict(self.scope)
        if s.target.id in own and not stored:
            name = web
            self.variable(web, INT)
        else:
            name = f"{s.target.id}#e{self.number_of(s)}"
            if s.target.id in own:
                self.variable(web, INT)
                first.append(self.stmt({"Let": {"name": web, "ty": INT, "init": self.local(name, INT)}}))
            else:
                place = self.scope[web]()
                first.append(self.assign(place, self.to(self.local(name, INT), place["t"], s)))
        self.at(s)
        i = self.local(name, INT)
        test = "Lt" if step > 0 else "Gt"
        cond = self.binary(test if within is None else test[0] + "e", i, high)
        update = self.core(INT, {"Update": {"target": i, "op": "Add" if step > 0 else "Sub", "value": self.int(abs(step)),
                                            "at": INT, "post": False}})
        inner = body(first)
        self.scope = {**self.scope, **saved}
        self.line = s.lineno
        return [self.stmt({"Block": [
            self.stmt({"Let": {"name": name, "ty": INT, "init": low}}),
            self.stmt({"Loop": {"label": None, "cond": cond, "update": [self.stmt({"Expr": update})], "body": inner,
                                "after": False}})]})]

    def s_Return(self, s):
        f = self.function
        if f.name == "__init__" and s.value is None:
            return [self.stmt({"Return": None})]
        if s.value is None:
            if self.con(f.ret) not in ("none", None):
                return [self.stmt({"Return": self.to(self.null(), f.ret, s)})]
            return [self.stmt({"Return": None})]
        if self.con(f.ret) == "none":
            e = self.effect(s.value)
            out = [] if e is None else e if isinstance(e, list) else [self.stmt({"Expr": e})]
            if isinstance(s.value, ast.Constant) and s.value.value is None:
                out = []
            return out + [self.stmt({"Return": None})]
        return [self.stmt({"Return": self.expr_for(s.value, f.ret, s)})]

    def s_With(self, s):
        """`with open(..) as f:`; what else a `with` can do is up to the object's own methods."""
        known = dict(self.scope)
        out = self.within(s.items, s)
        self.scope = {**self.scope, **known}
        return out

    def within(self, items, s):
        if not items:
            return self.block(s.body)
        before, after, always = self.entered(items[0], s)
        outer, self.pre = self.pre, []
        inner = self.within(items[1:], s)
        if after and always:
            inner = [self.stmt({"Try": {"resources": [], "body": inner, "catches": [], "finally": after}})]
        else:
            inner += after
        return outer + before + inner

    def raising(self, name, message):
        self.libraries.add(name)
        c = self.d.classes[name]
        return self.stmt({"Throw": self.core(self.class_type(c), {"New": {"ctor": "library", "args": [message] if message else []}})})

    def s_Assert(self, s):
        message = None if s.msg is None else self.text(self.expr(s.msg), s)
        test = self.negate(self.truth(s.test))
        out = [self.stmt({"If": {"c": test, "t": [self.raising("AssertionError", message or self.word(""))], "e": []}})]
        self.narrow(s.test, True)
        return out

    def s_Raise(self, s):
        if s.exc is None:
            if not getattr(self, "caught", None):
                raise Refused(s, "a raise outside of an except")
            return [self.stmt({"Throw": self.caught[-1]()})]
        e = s.exc
        if isinstance(e, ast.Name) and e.id in self.d.classes and getattr(e, "web", e.id) not in self.scope:
            e = ast.copy_location(ast.Call(e, [], []), e)
        e = self.expr(e)
        c = self.class_of(e)
        if self.con(e) is not None and not (c and c.exception):
            raise Refused(s, f"a raise of {show(e['t'])}")
        return [self.stmt({"Throw": e})]

    def s_Try(self, s):
        body = self.block(s.body)
        if s.orelse:
            flag = f"passed#{self.number_of(s)}"
            self.temps += 1
            if any(isinstance(n, (ast.Raise, ast.Call, ast.Subscript, ast.Assert, ast.BinOp)) for x in s.orelse for n in ast.walk(x)):
                # What the `else` raises is not caught here.
                body.append(self.assign(self.local(flag, BOOL), self.bool(True)))
                after = [self.stmt({"If": {"c": self.local(flag, BOOL), "t": self.block(s.orelse), "e": []}})]
                before = [self.stmt({"Let": {"name": flag, "ty": BOOL, "init": self.bool(False)}})]
            else:
                body += self.block(s.orelse)
                before = after = []
        else:
            before = after = []
        catches = []
        self.caught = getattr(self, "caught", None) or []
        for h in s.handlers:
            classes = self.handled(h)
            c = classes[0] if len(classes) == 1 else self.d.classes["Exception"]
            name = f"{h.name or 'error'}#h{self.number_of(h)}"
            t = self.class_type(c)
            saved = dict(self.scope)
            if h.name:
                self.scope[h.name] = lambda name=name, t=t: self.local(name, t)
            self.caught.append(lambda name=name, t=t: self.local(name, t))
            catches.append({"classes": [x.core for x in classes], "name": name, "ty": t, "body": self.block(h.body)})
            self.caught.pop()
            if h.name:
                self.scope.pop(h.name)
                if h.name in saved:
                    self.scope[h.name] = saved[h.name]
        last = self.block(s.finalbody)
        if last and after:
            inner = [*before, self.try_(body, catches, []), *after]
            return [self.try_(inner, [], last)]
        return [*before, self.try_(body, catches, last), *after]

    def try_(self, body, catches, last):
        return self.stmt({"Try": {"resources": [], "body": body, "catches": catches, "finally": last}})

    def handled(self, h):
        if h.type is None:
            self.libraries.add("Exception")
            return [self.d.classes["Exception"]]
        out = []
        for x in h.type.elts if isinstance(h.type, ast.Tuple) else [h.type]:
            c = self.d.classes.get(x.id) if isinstance(x, ast.Name) else None
            if not (c and c.exception):
                raise Refused(x, f"an except of {ast.unparse(x)}")
            if c.builtin:
                self.libraries.add(c.name)
            out.append(c)
        return out

    def s_Delete(self, s):
        out = []
        for t in s.targets:
            if not isinstance(t, ast.Subscript) or isinstance(t.slice, ast.Slice):
                raise Refused(s, f"del {ast.unparse(t)}")
            of = self.solid(self.expr(t.value))
            c = self.con(of)
            if c == "dict":
                key, value = self.types.find(of["t"]).args
                out.append(self.stmt({"Expr": self.op(value, "map.take", of, self.expr_for(t.slice, key, s))}))
            elif c == "list":
                out.append(self.stmt({"Expr": self.op(self.types.find(of["t"]).args[0], "list.take_at", of, self.whole(t.slice))}))
            elif (cls := self.class_of(of)) and cls.method("__delitem__"):
                m = self.d.ready(cls.method("__delitem__"))
                out.append(self.stmt({"Expr": self.invoke(of, m, [self.expr_for(t.slice, m.params[0][1], s)], s)}))
            elif c is not None:
                raise Refused(s, f"del of an element of {show(of['t'])}")
        return out


WORDS = {
    "Match": "a match statement", "Yield": "a generator", "YieldFrom": "a generator", "Await": "await",
    "AsyncFunctionDef": "an async function", "NamedExpr": "an assignment inside an expression",
    "Nonlocal": "nonlocal", "FunctionDef": "a function inside another", "ClassDef": "a class inside a function",
}


def blocks_of(s):
    for name in ("body", "orelse", "finalbody"):
        if isinstance(getattr(s, name, None), list) and getattr(s, name):
            yield name, getattr(s, name)
    for h in getattr(s, "handlers", []):
        yield h, h.body
