"""Writes the functions of a Python program as Core, and finds the types while it does.

Every function is read again and again until no type changes; what the last reading gives is the
program. An expression of Core is a dict with its type (a node of `shapes`), line and kind.
"""
import ast

from calls import HINTED, Calls
from program import MODULE
from scopes import COMPREHENSIONS, Refused, reads, targets
from shapes import BOOL, FLOAT, INT, NONE, PRIMS, Again, T, show

ARITHMETIC = {ast.Add: "Add", ast.Sub: "Sub", ast.Mult: "Mul", ast.BitAnd: "And", ast.BitOr: "Or", ast.BitXor: "Xor"}
COMPARE = {ast.Lt: "Lt", ast.LtE: "Le", ast.Gt: "Gt", ast.GtE: "Ge", ast.Eq: "Eq", ast.NotEq: "Ne"}
MIRROR = {"Lt": "Gt", "Le": "Ge", "Gt": "Lt", "Ge": "Le", "Eq": "Eq", "Ne": "Ne"}
OPERATORS = {ast.Add: "__add__", ast.Sub: "__sub__", ast.Mult: "__mul__", ast.Div: "__truediv__",
             ast.FloorDiv: "__floordiv__", ast.Mod: "__mod__"}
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
        t = self.types.new((id(node), tag), con, args)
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
        if a == "float" and b == "float":
            types.flags(e["t"], t)
            return e
        if a.startswith("class:") and b.startswith("class:"):
            if not self.class_of(e).extends(self.d.classes[b[6:]]):
                c = self.d.classes[b[6:]]
                if t.key is not None and c.extends(self.class_of(e)) is False:
                    shared = next((x for x in c.lineage() if self.class_of(e).extends(x) and not x.builtin), None)
                    if shared:
                        raise Refused(node, f"objects of {show(e['t'])} and {show(t)} in the same place; "
                                      f"annotate it with {shared.name}")
                raise Refused(node, f"{show(e['t'])} where {show(t)} belongs")
            return {**e, "t": e["t"]}
        if a == "int" and b == "float":
            raise Refused(node, "an int in the place of a float, which Python prints as an int; write it as a float")
        if a != b and {a, b} <= {"int", "float", "bool"}:
            raise Refused(node, f"values of the types {a} and {b} in the same place")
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
            return e
        raise Refused(node, f"{show(e['t'])} where a number belongs")

    def number(self, e, node):
        """`True` is 1 in arithmetic."""
        e = self.solid(e)
        if self.con(e) == "bool":
            return self.core(INT, {"Cond": {"c": e, "t": self.int(1), "e": self.int(0)}})
        if self.con(e) in ("int", "float", None):
            return e
        raise Refused(node, f"{show(e['t'])} where a number belongs")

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
        if c == "str":
            return self.long(e)
        if c == "none":
            return self.str("None")
        if c in ("fn", "stream"):
            raise Refused(node, f"the text of {show(e['t'])}")
        self.never_whole(e["t"], node)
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
        if c in ("int", "float", "bool", "none"):
            return self.text(e, node)
        if c in ("fn", "stream"):
            raise Refused(node, f"the text of {show(e['t'])}")
        self.never_whole(e["t"], node)
        return self.op(t, "literal", e)

    def never_whole(self, t, node):
        t = self.types.find(t)
        if t.con == "float" and t.long:
            raise Refused(node, "the text of a sum of floats, which is the int 0 where there are none; "
                          "start the sum with 0.0: sum(values, 0.0)")
        for a in t.args if t.con != "fn" else ():
            self.never_whole(a, node)

    # ---- truth

    def truth(self, node):
        """The expression as a condition."""
        self.at(node)
        if isinstance(node, ast.BoolOp):
            both = isinstance(node.op, ast.And)
            known = dict(self.narrowed)
            out = self.truth(node.values[0])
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
                raise Refused(node, "a test of an optional value that is computed; put it in a variable")
            return self.logic(True, there, inner)
        cls = self.class_of(e)
        if cls:
            if cls.method("__bool__"):
                return self.invoke(e, cls.method("__bool__"), [], node)
            if cls.method("__len__"):
                return self.binary("Ne", self.invoke(e, cls.method("__len__"), [], node), self.int(0))
            return self.bool(True)
        if c == "tuple":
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
        if name == "Op" and v[0] in ("tuple.get", "entry.key", "entry.value", "len", "str.len", "list.at", "str.at", "text"):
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
        return self.new(node, con, con, [self.new(node, a) for a in args])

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
        if name in self.scope:
            e = self.scope[name]()
            c = self.narrowed.get(name)
            if c and self.class_of(self.solid(e)) is not c:
                e = self.solid(e)
                return self.core(self.class_type(c), {"Cast": e}) if c.extends(self.class_of(e)) else e
            return e
        if node.id in self.d.globals:
            return self.core(self.d.globals[node.id], {"Static": {"class": MODULE, "name": node.id}})
        library = self.d.library(node)
        if library in CONSTANTS:
            return self.core(FLOAT, {"Float": CONSTANTS[library]})
        if node.id in self.d.functions:
            return self.function_value(node, self.d.functions[node.id])
        if node.id in self.d.classes:
            raise Refused(node, f"the class {node.id} as a value")
        raise Refused(node, f"the name {node.id}")

    def function_value(self, node, f):
        params = [(self.fresh(p.split("#")[0]), t) for p, t in f.params]
        call = self.call_function(f, [self.local(p, t) for p, t in params])
        return self.function_core(params, call, self.new(node, "fn", "fn", [*(t for _, t in params), f.ret]))

    def function_core(self, params, result, t=None):
        fn = t or T("fn", [*(t for _, t in params), result["t"]])
        body = "Expr" if self.con(result) == "none" else "Return"
        return self.core(fn, {"Lambda": {
            "params": [{"name": p, "ty": t} for p, t in params], "body": [{"l": self.line, "k": {body: result}}]}})

    def e_Attribute(self, node):
        library = self.d.library(node)
        if library:
            if library in CONSTANTS:
                return self.core(FLOAT, {"Float": CONSTANTS[library]})
            raise Refused(node, library)
        if isinstance(node.value, ast.Name) and node.value.id in self.d.classes \
                and getattr(node.value, "web", node.value.id) not in self.scope:
            c = self.d.classes[node.value.id]
            if c.kind == "enum" and node.attr in dict(c.members):
                return self.core(self.class_type(c), {"Enum": {"class": c.core, "name": node.attr}})
            return self.static(c, node)
        e = self.solid(self.expr(node.value))
        if self.con(e) is None:
            return self.unknown(node)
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
            return self.static(c, node)
        if m:
            raise Refused(node, f"the method {node.attr} as a value")
        raise Refused(node, f"the attribute {node.attr} of {c.name}")

    def field(self, e, owner, name):
        return self.core(owner.fields[name], {"Field": {"obj": e, "class": owner.core, "name": name}})

    def static(self, c, node):
        owner = c.static(node.attr)
        if owner is None:
            raise Refused(node, f"{node.attr} of the class {c.name}")
        return self.core(owner.statics[node.attr][0], {"Static": {"class": owner.core, "name": node.attr}})

    def e_List(self, node):
        t = self.container(node, "list", ["item"])
        return self.op(t, "list.new") if not node.elts else self.op(t, "list.with", *self.elements(node.elts, t))

    def e_Set(self, node):
        t = self.container(node, "set", ["item"])
        return self.op(t, "set.with", *self.elements(node.elts, t))

    def elements(self, items, t):
        out = []
        item = self.types.find(t).args[0]
        for x in items:
            if isinstance(x, ast.Starred):
                raise Refused(x, "a * in a list")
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
        if not node.elts:
            raise Refused(node, "an empty tuple")
        types = self.container(node, "tuple", range(len(node.elts))).args
        for x, t in zip(node.elts, types):
            if isinstance(x, ast.Starred):
                raise Refused(x, "a * in a tuple")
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
        return self.concat(parts)

    def concat(self, parts):
        t = T("str")
        t.long = True
        if len(parts) == 1 and self.con(parts[0]) == "str":
            return self.long(parts[0])
        return self.core(t, {"Concat": parts}) if parts else self.str("")

    def formatted(self, v):
        self.at(v.value)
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
        first = self.expr(node.values[0])
        kinds = []
        for i, v in enumerate(node.values):
            kinds.append(self.con(self.expr(v)))
            self.narrow(v, isinstance(node.op, ast.And))
        self.narrowed = known
        if all(k in ("bool", None) for k in kinds):
            return self.truth(node)
        if len(node.values) == 2 and isinstance(node.op, ast.Or) and self.simple(first):
            t = self.new(node, "result")
            other = self.expr_for(node.values[1], t, node)
            here = self.to(self.solid(first), t, node)
            test = self.is_true(first, node)
            return self.core(t, {"Cond": {"c": test, "t": self.again(here, t), "e": self.again(other, t)}})
        raise Refused(node, f"{ast.unparse(node)}, whose value is not a bool")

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
        l, r = self.expr(node.left), self.expr(node.right)
        return self.arithmetic(node.op, l, r, node)

    def arithmetic(self, op, l, r, node):
        l, r = self.solid(l), self.solid(r)
        a, b = self.con(l), self.con(r)
        if a is None or b is None:
            return self.unknown(node)
        kind = type(op)
        for x, y in ((l, r),):
            c = self.class_of(x)
            m = c and kind in OPERATORS and c.method(OPERATORS[kind])
            if m:
                return self.invoke(x, m, [self.to(y, m.params[0][1], node)], node)
        if a == "str" and b == "str" and kind is ast.Add:
            parts = []
            for x in (l, r):
                k = x["k"]
                parts += k["Concat"] if isinstance(k, dict) and "Concat" in k else [x]
            return self.concat(parts)
        if kind is ast.Mod and a == "str":
            raise Refused(node, "the % that formats a text; use an f-string")
        if kind is ast.Mult and {a, b} & {"str", "list"}:
            x, n = (l, r) if a in ("str", "list") else (r, l)
            n = self.number(n, node)
            if self.con(x) == "str":
                return self.op(self.new(node, "text", "str"), "str.repeated", self.long(x), n) if self.mark_long(node) else x
            k = x["k"]
            if isinstance(k, dict) and "Op" in k and k["Op"][0] == "list.with" and len(k["Op"][1]) == 1:
                return self.op(x["t"], "list.copies", self.op(INT, "math.max", n, self.int(0)) if not self.natural(n) else n, k["Op"][1][0])
            return self.op(x["t"], "list.repeated", x, n)
        if a == "list" and b == "list" and kind is ast.Add:
            self.types.unify(l["t"], r["t"], node)
            return self.op(l["t"], "list.joined", l, r)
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
                whole = all(self.con(x) == "int" or self.types.find(x["t"]).long for x in (l, r))
                t = self.new(node, "sum", "float") if whole else FLOAT
                if whole:
                    self.types.find(t).long = True
                return self.binary(ARITHMETIC[kind], self.float(l, node), self.float(r, node), t)
        if kind is ast.Div:
            if ints:
                return self.op(FLOAT, "int.quotient", l, r)
            return self.op(FLOAT, "float.quotient", self.float(l, node), self.float(r, node))
        if kind in (ast.FloorDiv, ast.Mod):
            name = "floor_div" if kind is ast.FloorDiv else "floor_mod"
            if ints:
                return self.op(INT, f"int.{name}", l, r)
            return self.op(FLOAT, f"float.{name}", self.float(l, node), self.float(r, node))
        if kind is ast.Pow:
            if ints:
                if isinstance(r["k"], dict) and "Int" in r["k"] and r["k"]["Int"] < 0:
                    return self.op(FLOAT, "float.power", self.float(l, node), self.float(r, node))
                return self.op(INT, "int.power", l, r)
            return self.op(FLOAT, "float.power", self.float(l, node), self.float(r, node))
        if ints and kind in (ast.LShift, ast.RShift):
            return self.op(INT, "int.shl" if kind is ast.LShift else "int.shr", l, r)
        raise Refused(node, f"{ast.unparse(node)}, on {show(l['t'])} and {show(r['t'])}")

    def mark_long(self, node):
        t = self.types.find(self.new(node, "text", "str"))
        t.long = True
        return True

    @staticmethod
    def natural(e):
        k = e["k"]
        return isinstance(k, dict) and ("Int" in k and k["Int"] >= 0 or "Op" in k and k["Op"][0] in ("len", "str.len"))

    def e_Compare(self, node):
        left = self.expr(node.left)
        out = None
        for i, (op, right) in enumerate(zip(node.ops, node.comparators)):
            r = right if isinstance(op, (ast.In, ast.NotIn)) else self.expr(right)
            if i + 1 < len(node.ops) and not self.simple(r):
                raise Refused(node, f"{ast.unparse(node)}, whose middle is computed; put it in a variable")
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
        if c:
            return self.compare_objects(name, l, r, c, node)
        if {a, b} <= {"int", "float", "bool"}:
            if a == b == "bool" and name in ("Eq", "Ne"):
                return self.binary(name, l, r)
            l, r = self.number(l, node), self.number(r, node)
            if self.con(l) != self.con(r):
                whole = l if self.con(l) == "int" else r
                if not (isinstance(whole["k"], dict) and "Int" in whole["k"]):
                    l, r = self.exactly(l, node), self.exactly(r, node)
                else:
                    l, r = self.float(l, node), self.float(r, node)
            return self.binary(name, l, r)
        if a != b:
            raise Refused(node, f"a comparison of {show(l['t'])} and {show(r['t'])}")
        if a == "str":
            if self.types.is_char(l["t"]) and self.types.is_char(r["t"]):
                return self.binary(name, self.character(l), self.character(r))
            l, r = self.long(l), self.long(r)
        else:
            self.types.unify(l["t"], r["t"], node)
        if name in ("Eq", "Ne"):
            e = self.op(BOOL, "equals", l, r)
            return self.negate(e) if name == "Ne" else e
        return self.binary(name, self.op(INT, "compare", l, r), self.int(0))

    def exactly(self, e, node):
        """An int that is compared with a float: all of its digits count."""
        return self.op(FLOAT, "int.as_float", e) if self.con(e) == "int" else e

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
        m = c.method(ORDERS[name])
        if m:
            return self.invoke(l, m, [r], node)
        m = c.method(ORDERS[MIRROR[name]])
        if m:
            return self.invoke(r, m, [l], node)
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
        if c == "tuple":
            i = self.expr(node.slice)["k"]
            n = len(self.types.find(e["t"]).args)
            if not (isinstance(i, dict) and "Int" in i and -n <= i["Int"] < n):
                raise Refused(node, "an index into a tuple that is not a constant")
            return self.part(e, i["Int"] % n)
        cls = self.class_of(e)
        if cls and cls.method("__getitem__"):
            m = cls.method("__getitem__")
            return self.invoke(e, m, [self.expr_for(node.slice, m.params[0][1], node)], node)
        raise Refused(node, f"an index into {show(e['t'])}")

    def part(self, e, i, name=None):
        t = self.types.find(e["t"]).args[i]
        if isinstance(e["k"], dict) and "Op" in e["k"] and e["k"]["Op"][0] == "tuple.new" and all(map(self.simple, e["k"]["Op"][1])):
            return e["k"]["Op"][1][i]
        return self.op(t, "tuple.get", e, self.int(i), *([self.word(name)] if name else []))

    def slice(self, e, node):
        s = node.slice
        c = self.con(e)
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
        if len(given) != len(params) or node.args.defaults or node.args.vararg:
            raise Refused(node, "a lambda with these parameters")
        saved = dict(self.scope)
        ps = []
        for a, t in zip(given, params):
            name = f"{a.arg}#l{self.number_of(a)}"
            ps.append((name, t))
            self.scope[a.arg] = lambda name=name, t=t: self.local(name, t)
        result = self.expr(node.body)
        self.scope = saved
        t = self.new(node, "result")
        result = self.to(result, t, node)
        return self.function_core(ps, {**result, "t": t} if self.con(result) != "none" else result,
                                  self.new(node, "fn", "fn", [*(t for _, t in ps), t]))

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
        t = self.types.find(s["t"]).args[0]
        name = self.element(g.target, t)
        known = dict(self.narrowed)
        try:
            for c in g.ifs:
                s = self.op(s["t"], "stream.filter", s, self.function_core([(name, t)], self.truth(c)))
                self.narrow(c, True)
            return self.given(node, s, name, t, rest, parts)
        finally:
            self.narrowed = known

    def given(self, node, s, name, t, rest, parts):
        """What a comprehension makes of the elements `name` of `s`, or of the loops in it."""
        if rest:
            inner = self.generated(node, rest, parts)
            return self.op(inner["t"], "stream.flat_map", s, self.function_core([(name, t)], inner))
        if len(parts) == 2:
            return s, name, t
        e = self.expr(parts[0])
        if e["k"] == {"Local": name}:
            return s
        item = self.new(parts[0], "given")
        e = self.to(e, item, parts[0])
        e = self.again(e, item)
        return self.op(self.stream_type(node, item), "stream.map", s, self.function_core([(name, t)], {**e, "t": item}))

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
            raise Refused(node, "a dict comprehension with two loops")
        saved = dict(self.scope)
        s, name, t = self.generated(node, node.generators, [node.key, node.value])
        out = self.container(node, "dict", ["key", "value"])
        self.types.find(out).plain = True
        key, value = self.types.find(out).args
        k = self.expr_for(node.key, key, node.key)
        v = self.expr_for(node.value, value, node.value)
        self.scope = saved
        fns = [self.function_core([(name, t)], {**e, "t": x}) for e, x in ((k, key), (v, value))]
        return self.op(out, "stream.collect", s, self.op(T("collector", [t, out]), "into.linked_map", *fns))

    def e_GeneratorExp(self, node):
        raise Refused(node, "a generator that is kept; use a list")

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
        t = t or self.types.new((id(self.function), "local", web))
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

    def s_Assign(self, s):
        if len(s.targets) > 1:
            if not all(isinstance(t, ast.Name) for t in s.targets) or not isinstance(s.value, (ast.Constant, ast.Name)):
                raise Refused(s, "an assignment to several targets")
            return [x for t in s.targets for x in self.store(t, self.expr(s.value), s)]
        target = s.targets[0]
        if isinstance(target, (ast.Tuple, ast.List)):
            return self.unpack(target, s)
        return self.store(target, self.expr_in(target, s.value), s)

    def expr_in(self, target, value):
        """The value that goes into `target`: a container that is written there is of its type."""
        if isinstance(value, HINTED):
            if isinstance(target, ast.Name):
                self.hints[id(value)] = self.types.new((id(self.function), "local", getattr(target, "web", target.id)))
            elif isinstance(target, ast.Attribute) and isinstance(target.value, ast.Name):
                place = ast.copy_location(ast.Attribute(target.value, target.attr, ast.Load()), target)
                self.hints[id(value)] = self.expr(place)["t"]
        return self.expr(value)

    def store(self, target, e, s):
        """`target = e`."""
        if isinstance(target, ast.Name):
            web = getattr(target, "web", target.id)
            if target.id in self.d.globals and web not in self.scope:
                place = self.core(self.d.globals[target.id], {"Static": {"class": MODULE, "name": target.id}})
                return [self.assign(place, self.to(e, place["t"], s))]
            if target.id in self.function.scopes.lets.get(id(s), ()):
                t = self.types.new((id(self.function), "local", web))
                e = self.to(e, t, s)
                self.variable(web)
                return [self.stmt({"Let": {"name": web, "ty": t, "init": self.typed(e, t)}})]
            if web not in self.scope:
                raise Refused(target, f"the name {target.id}")
            place = self.scope[web]()
            if "Local" not in place["k"]:
                raise Refused(target, "a new value for a name that a loop gives its value")
            return [self.assign(place, self.typed(self.to(e, place["t"], s), place["t"]))]
        if isinstance(target, ast.Attribute):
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
        if isinstance(target.slice, ast.Slice):
            raise Refused(target, "an assignment to a slice")
        of = self.solid(self.expr(target.value))
        c = self.con(of)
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
            m = cls.method("__setitem__")
            return self.invoke(of, m, [self.expr_for(target.slice, m.params[0][1], s), self.to(e, m.params[1][1], s)], s)
        raise Refused(target, f"an assignment to an element of {show(of['t'])}")

    def assign(self, place, value):
        return self.stmt({"Expr": self.core(place["t"], {"Assign": {"target": place, "value": value}})})

    def temporary(self, base, e):
        name = self.fresh(base)
        t = e["t"]
        self.pre.append(self.stmt({"Let": {"name": name, "ty": t, "init": e}}))
        return self.local(name, t)

    def unpack(self, target, s):
        """`a, b = ...`."""
        given = s.value
        if any(isinstance(t, ast.Starred) for t in target.elts):
            raise Refused(target, "a * in the targets of an assignment")
        if isinstance(given, (ast.Tuple, ast.List)):
            if len(given.elts) != len(target.elts):
                raise Refused(s, "an assignment with more or fewer values than targets")
            swapped = self.swap(target.elts, given.elts, s)
            if swapped is not None:
                return swapped
            return self.assign_all(list(zip(target.elts, given.elts)), s)
        e = self.solid(self.expr(given))
        c = self.con(e)
        if c is None:
            for t in target.elts:
                if isinstance(t, ast.Name) and t.id in self.function.scopes.lets.get(id(s), ()):
                    self.variable(getattr(t, "web", t.id))
            self.unknown(given)
            return []
        n = len(target.elts)
        if c == "tuple":
            if len(self.types.find(e["t"]).args) != n:
                raise Refused(s, f"{show(e['t'])} taken apart into {n}")
            if not self.simple(e):
                e = self.temporary("parts", e)
            parts = [self.part(e, i, t.id if isinstance(t, ast.Name) else None) for i, t in enumerate(target.elts)]
        elif c == "list":
            if not self.simple(e):
                e = self.temporary("parts", e)
            test = self.binary("Ne", self.op(INT, "len", e), self.int(n))
            self.pre.append(self.stmt({"If": {"c": test, "t": [self.raising(
                "ValueError", self.word(f"not {n} values to unpack"))], "e": []}}))
            parts = [self.op(self.types.find(e["t"]).args[0], "list.at", e, self.int(i)) for i in range(n)]
        else:
            raise Refused(s, f"{show(e['t'])} taken apart")
        out = []
        for t, v in zip(target.elts, parts):
            if isinstance(t, (ast.Tuple, ast.List)):
                raise Refused(t, "targets inside targets")
            out += self.store(t, v, s)
        return out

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
            held = [(t, v if isinstance(v, ast.Constant) else self.temporary("value", self.expr(v))) for t, v in pairs]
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
        key = (id(self.function), "local", web)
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
        place = self.expr(load)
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
        return out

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
        cond = None if always else self.truth(s.test)
        if self.pre:
            raise Refused(s, "a condition that needs steps of its own")
        label, body = self.looped(s)
        known = dict(self.narrowed)
        self.narrow(s.test, True)
        inner = body()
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
        if self.changed_inside(s):
            raise Refused(s, "a loop over something that its body changes")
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

    def take_apart(self, target, whole, t, own):
        parts = self.types.find(t)
        if parts.con is None:
            for n in targets(target):
                if n in own:
                    self.variable(self.web_of(target, n))
            return []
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

    def counted(self, s, own, body):
        low, high, step = self.range(s.iter)
        web = getattr(s.target, "web", s.target.id)
        stored = any(isinstance(n, ast.Name) and isinstance(n.ctx, ast.Store) and n.id == s.target.id
                     for b in s.body for n in ast.walk(b))
        last = s.iter.args[0 if len(s.iter.args) == 1 else 1]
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
        cond = self.binary("Lt" if step > 0 else "Gt", i, high)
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
            raise Refused(h, "an except without a class")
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
            elif c is not None:
                raise Refused(s, f"del of an element of {show(of['t'])}")
        return out


WORDS = {
    "With": "a with statement", "Import": "an import inside a function", "ImportFrom": "an import inside a function",
    "Match": "a match statement", "Yield": "a generator", "YieldFrom": "a generator", "Await": "await",
    "AsyncFunctionDef": "an async function", "NamedExpr": "an assignment inside an expression",
    "Nonlocal": "nonlocal", "FunctionDef": "a function inside another", "ClassDef": "a class inside a function",
}
CONSTANTS = {"math.pi": "3.141592653589793", "math.e": "2.718281828459045", "math.tau": "6.283185307179586",
             "math.inf": "Infinity"}
