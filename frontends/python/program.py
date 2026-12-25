"""What a Python program declares: its classes, functions and constants, with their types."""
import ast

from scopes import Refused, Scopes, targets
from shapes import BOOL, INT, NONE

# The exceptions of the language, each with the one it extends. `messages` are those that raising
# by hand and by an operation can give.
EXCEPTIONS = {
    "Exception": None, "ArithmeticError": "Exception", "ZeroDivisionError": "ArithmeticError",
    "OverflowError": "ArithmeticError", "LookupError": "Exception", "IndexError": "LookupError",
    "KeyError": "LookupError", "ValueError": "Exception", "TypeError": "Exception",
    "RuntimeError": "Exception", "NotImplementedError": "RuntimeError", "AssertionError": "Exception",
    "StopIteration": "Exception", "AttributeError": "Exception", "PermissionError": "OSError",
    "OSError": "Exception", "FileNotFoundError": "OSError", "TimeoutError": "OSError",
}
SPECIAL = {"__init__", "__str__", "__repr__", "__eq__", "__lt__", "__le__", "__gt__", "__ge__", "__hash__", "__len__",
           "__contains__", "__getitem__", "__setitem__", "__add__", "__sub__", "__mul__", "__neg__", "__bool__",
           "__call__", "__truediv__", "__floordiv__", "__mod__", "__post_init__"}
MODULES = {"dataclasses", "enum", "typing", "math", "collections", "abc", "heapq", "operator", "sys", "__future__", "functools"}


class Function:
    def __init__(self, node, cls, kind):
        self.node, self.cls, self.kind = node, cls, kind
        self.name = node.name
        self.params = []
        self.defaults = {}
        self.ret = None
        self.scopes = None
        self.property = False
        self.abstract = False
        self.overrides = None

    @property
    def core(self):
        return f"{HOOKS.get(self.name, self.name)}/{len(self.params)}"

    @property
    def owner(self):
        return self.cls.core if self.cls else MODULE


HOOKS = {"__eq__": "equals", "__hash__": "hashCode", "__init__": "<init>", "__str__": "toString",
         "__repr__": "toString", "__len__": "len", "__contains__": "contains", "__getitem__": "get",
         "__setitem__": "set", "__add__": "add", "__sub__": "sub", "__mul__": "mul", "__neg__": "neg",
         "__bool__": "is_true", "__call__": "call", "__truediv__": "div", "__floordiv__": "floor_div",
         "__mod__": "rem", "__lt__": "less", "__le__": "at_most", "__gt__": "greater", "__ge__": "at_least"}
MODULE = "program"


class Class:
    def __init__(self, name, node, base):
        self.name, self.node, self.base = name, node, base
        self.fields = {}
        self.methods = {}
        self.statics = {}
        self.kind = "class"
        self.data = None
        self.members = []
        self.abstract = False
        self.builtin = node is None

    @property
    def core(self):
        return self.name

    def lineage(self):
        c = self
        while c is not None:
            yield c
            c = c.base

    def method(self, name):
        return next((c.methods[name] for c in self.lineage() if name in c.methods), None)

    def field(self, name):
        return next((c for c in self.lineage() if name in c.fields), None)

    def static(self, name):
        return next((c for c in self.lineage() if name in c.statics), None)

    def extends(self, other):
        return any(c is other for c in self.lineage())

    @property
    def exception(self):
        return self.kind == "exception"


class Declared:
    """The classes and functions of the program, and the statements that it starts with."""

    def __init__(self, tree, types):
        self.types = types
        self.classes = {}
        self.functions = {}
        self.imports = {}
        self.body = []
        self.globals = {}
        # The types that the program gives a name: those that its annotations use.
        named = {n.id for a in ast.walk(tree) for x in ("annotation", "returns") if getattr(a, x, None) is not None
                 for n in ast.walk(getattr(a, x)) if isinstance(n, ast.Name)}
        self.aliases = {}
        for name, base in EXCEPTIONS.items():
            self.exception(name, base)
        for s in tree.body:
            if isinstance(s, (ast.Import, ast.ImportFrom)):
                self.imported(s)
            elif isinstance(s, ast.ClassDef):
                self.declare_class(s)
            elif isinstance(s, ast.FunctionDef):
                if s.name in self.functions:
                    raise Refused(s, f"a second function called {s.name}")
                self.functions[s.name] = Function(s, None, "static")
            elif isinstance(s, ast.Expr) and isinstance(s.value, ast.Constant):
                continue
            elif isinstance(s, ast.Assign) and isinstance(s.targets[0], ast.Name) and s.targets[0].id in named:
                self.aliases[s.targets[0].id] = s.value
            else:
                self.body.append(s)
        for c in list(self.classes.values()):
            if c.node is not None:
                self.members(c)
        for c in self.classes.values():
            for m in c.methods.values():
                above = c.base.method(m.name) if c.base else None
                m.overrides = above if above and m.name != "__init__" else None

    def exception(self, name, base):
        if name not in self.classes:
            c = Class(name, None, self.exception(base, EXCEPTIONS[base]) if base else None)
            c.kind = "exception"
            self.classes[name] = c
        return self.classes[name]

    def imported(self, s):
        if isinstance(s, ast.Import):
            for a in s.names:
                if a.name not in MODULES:
                    raise Refused(s, f"the module {a.name}")
                self.imports[a.asname or a.name] = (a.name, None)
        else:
            if s.module not in MODULES:
                raise Refused(s, f"the module {s.module}")
            for a in s.names:
                self.imports[a.asname or a.name] = (s.module, a.name)

    def library(self, node):
        """The name in the standard library that `node` stands for: `math.sqrt`."""
        if isinstance(node, ast.Name) and node.id in self.imports:
            module, name = self.imports[node.id]
            return f"{module}.{name}" if name else module
        if isinstance(node, ast.Attribute):
            of = self.library(node.value)
            return f"{of}.{node.attr}" if of else None
        return None

    # ---- classes

    def declare_class(self, s):
        base = None
        kind = "class"
        abstract = False
        for b in s.bases:
            library = self.library(b)
            if library in ("enum.Enum", "enum.IntEnum"):
                if library == "enum.IntEnum":
                    raise Refused(b, "an IntEnum")
                kind = "enum"
            elif library == "abc.ABC":
                abstract = True
            elif isinstance(b, ast.Name) and b.id in self.classes:
                if base is not None:
                    raise Refused(b, "a class that extends two others")
                base = self.classes[b.id]
                kind = base.kind
                if kind == "enum":
                    raise Refused(b, "an enum that extends another")
            else:
                raise Refused(b, f"a class that extends {ast.unparse(b)}")
        if s.keywords:
            raise Refused(s, "a class with keywords")
        if s.name in self.classes:
            raise Refused(s, f"a second class called {s.name}")
        c = Class(s.name, s, base)
        c.kind, c.abstract = kind, abstract
        for d in s.decorator_list:
            call = d if isinstance(d, ast.Call) else None
            name = self.library(call.func if call else d)
            if name == "functools.total_ordering":
                raise Refused(d, "the decorator total_ordering")
            if name != "dataclasses.dataclass":
                raise Refused(d, f"the decorator {ast.unparse(d)}")
            c.data = {"order": False, "frozen": False, "eq": True, "repr": True}
            for k in call.keywords if call else []:
                if k.arg not in ("order", "frozen", "eq", "repr", "slots") or not isinstance(k.value, ast.Constant):
                    raise Refused(d, f"the option {k.arg} of dataclass")
                c.data[k.arg] = k.value.value
        self.classes[s.name] = c

    def members(self, c):
        key = c.name
        c.defaults = {}
        for s in c.node.body:
            if isinstance(s, ast.Pass) or isinstance(s, ast.Expr) and isinstance(s.value, ast.Constant):
                continue
            if isinstance(s, ast.FunctionDef):
                self.method(c, s)
            elif isinstance(s, ast.AnnAssign) and isinstance(s.target, ast.Name) and c.kind != "enum":
                t = self.annotation(s.annotation, (key, s.target.id))
                if c.data is not None:
                    if isinstance(s.annotation, ast.Subscript) and ast.unparse(s.annotation.value).endswith("ClassVar"):
                        raise Refused(s, "a ClassVar")
                    c.fields[s.target.id] = t
                    c.defaults[s.target.id] = s.value
                elif s.value is not None:
                    c.statics[s.target.id] = (t, s.value)
                else:
                    c.fields[s.target.id] = t
            elif isinstance(s, ast.Assign) and len(s.targets) == 1 and isinstance(s.targets[0], ast.Name):
                name = s.targets[0].id
                if c.kind == "enum":
                    c.members.append((name, s.value))
                else:
                    c.statics[name] = (self.types.new((key, name)), s.value)
            else:
                raise Refused(s, "this statement in a class")
        for m in c.methods.values():
            if m.kind == "instance":
                this = m.node.args.args[0].arg
                for n in ast.walk(m.node):
                    if (isinstance(n, (ast.Attribute, ast.AnnAssign))):
                        a = n.target if isinstance(n, ast.AnnAssign) else n
                        if not (isinstance(a, ast.Attribute) and isinstance(a.ctx, ast.Store)
                                and isinstance(a.value, ast.Name) and a.value.id == this):
                            continue
                        if isinstance(n, ast.AnnAssign) and not self.known(c, a.attr):
                            c.fields[a.attr] = self.annotation(n.annotation, (key, a.attr))
                for n in ast.walk(m.node):
                    if isinstance(n, ast.Attribute) and isinstance(n.ctx, ast.Store) and isinstance(n.value, ast.Name) \
                            and n.value.id == this and not self.known(c, n.attr):
                        c.fields[n.attr] = self.types.new((key, n.attr))

    @staticmethod
    def known(c, name):
        if c.static(name):
            raise Refused(c.node, f"{name}, which is an attribute of the class and of its objects")
        m = c.method(name)
        return c.field(name) or m

    def method(self, c, s):
        if s.name.startswith("__") and s.name not in SPECIAL:
            raise Refused(s, f"the method {s.name}")
        kind, is_property, is_abstract = "instance", False, False
        for d in s.decorator_list:
            name = d.id if isinstance(d, ast.Name) else None
            if name in ("staticmethod", "classmethod"):
                kind = "static" if name == "staticmethod" else "class"
            elif name == "property":
                is_property = True
            elif self.library(d) == "abc.abstractmethod":
                is_abstract = True
                c.abstract = True
            else:
                raise Refused(d, f"the decorator {ast.unparse(d)}")
        if s.name in c.methods:
            raise Refused(s, f"a second method called {s.name}")
        m = Function(s, c, kind)
        m.property, m.abstract = is_property, is_abstract
        c.methods[s.name] = m

    # ---- types

    def annotation(self, a, key):
        """The type that an annotation names; `key` is what it annotates."""
        types = self.types
        if isinstance(a, ast.Constant):
            if a.value is None:
                return NONE
            if isinstance(a.value, str):
                return self.annotation(ast.parse(a.value, mode="eval").body, key)
        name = self.library(a) or (a.id if isinstance(a, ast.Name) else None)
        if name in self.aliases:
            return self.annotation(self.aliases[name], key)
        if isinstance(a, ast.Name) and a.id in self.classes:
            return types.new((key, "class", a.id), f"class:{a.id}")
        if name in ("int", "float", "bool"):
            return {"int": INT, "bool": BOOL}.get(name) or types.new((key, "float"), "float")
        if name == "str":
            return types.new((key, "str"), "str")
        if name == "None":
            return NONE
        if isinstance(a, ast.BinOp) and isinstance(a.op, ast.BitOr):
            for x, y in ((a.left, a.right), (a.right, a.left)):
                if isinstance(y, ast.Constant) and y.value is None:
                    return self.optional(x, key)
            raise Refused(a, f"the type {ast.unparse(a)}")
        if isinstance(a, ast.Subscript):
            of = self.library(a.value) or (a.value.id if isinstance(a.value, ast.Name) else "")
            of = of.rsplit(".", 1)[-1].lower()
            args = a.slice.elts if isinstance(a.slice, ast.Tuple) else [a.slice]
            if of == "optional":
                return self.optional(args[0], key)
            if of == "final":
                return self.annotation(args[0], key)
            if of == "tuple":
                if any(isinstance(x, ast.Constant) and x.value is Ellipsis for x in args):
                    raise Refused(a, "a tuple of any length")
                return types.new((key, "tuple"), "tuple",
                                 [self.annotation(x, (key, i)) for i, x in enumerate(args)])
            arity = {"list": 1, "set": 1, "deque": 1, "dict": 2, "defaultdict": 2, "sequence": 1, "iterable": 1,
                     "mapping": 2, "counter": 1}.get(of)
            if arity == len(args):
                con = {"defaultdict": "dict", "sequence": "list", "iterable": "list", "mapping": "dict",
                       "counter": "dict"}.get(of, of)
                parts = [self.annotation(x, (key, i)) for i, x in enumerate(args)]
                return types.new((key, con), con, parts + ([INT] if of == "counter" else []))
            if of == "callable" and len(args) == 2 and isinstance(args[0], ast.List):
                parts = [self.annotation(x, (key, i)) for i, x in enumerate([*args[0].elts, args[1]])]
                return types.new((key, "fn"), "fn", parts)
        if name in ("list", "dict", "set"):
            return types.new((key, name), name, [types.new((key, i)) for i in range(2 if name == "dict" else 1)])
        raise Refused(a, f"the type {ast.unparse(a)}")

    def optional(self, a, key):
        inner = self.annotation(a, (key, "some"))
        return inner if self.types.con(inner) == "opt" else self.types.new((key, "opt"), "opt", [inner])

    def signatures(self):
        """The types of what every function takes and gives."""
        for f in self.all():
            a = f.node.args
            if a.vararg or a.kwarg or a.kwonlyargs or a.posonlyargs:
                raise Refused(f.node, f"the parameters of {f.name}, which are not all plain ones")
            args = a.args[1:] if f.kind in ("instance", "class") else a.args
            key = (f.owner, f.name)
            f.params = []
            for p in args:
                other = f.kind == "instance" and f.name in ("__eq__", "__lt__", "__le__", "__gt__", "__ge__")
                if other:
                    t = self.types.new((key, p.arg, "class"), f"class:{f.cls.name}")
                elif p.annotation is None:
                    raise Refused(p, f"the parameter {p.arg} without a type")
                else:
                    t = self.annotation(p.annotation, (key, p.arg))
                f.params.append((p.arg, t))
            for p, d in zip(reversed(args), reversed(a.defaults)):
                f.defaults[p.arg] = d
            if f.name == "__init__":
                f.ret = NONE
            elif f.node.returns is not None:
                f.ret = self.annotation(f.node.returns, (key, "return"))
            elif f.name in ("__str__", "__repr__"):
                f.ret = self.types.new((key, "return", "str"), "str")
            elif f.name in ("__len__", "__hash__"):
                f.ret = INT
            elif f.name in ("__eq__", "__lt__", "__le__", "__gt__", "__ge__", "__contains__", "__bool__"):
                f.ret = BOOL
            elif any(isinstance(n, ast.Return) and n.value is not None for n in ast.walk(f.node)):
                f.ret = self.types.new((key, "return"))
            else:
                f.ret = NONE
        for f in self.all():
            if f.overrides:
                above = f.overrides
                if len(above.params) != len(f.params) or above.property != f.property:
                    raise Refused(f.node, f"{f.name}, which takes other parameters than the method it overrides")
                for (_, x), (_, y) in zip(above.params, f.params):
                    self.types.unify(x, y, f.node)
                if self.types.con(above.ret) == self.types.con(f.ret):
                    self.types.unify(above.ret, f.ret, f.node)

    def all(self):
        yield from self.functions.values()
        for c in self.classes.values():
            yield from c.methods.values()

    def scopes(self):
        module = {n for s in self.body for n in self._stored(s)}
        self.module_names = module
        for f in self.all():
            shared = {n for s in ast.walk(f.node) if isinstance(s, ast.Global) for n in s.names}
            for n in ast.walk(f.node):
                if isinstance(n, (ast.FunctionDef, ast.ClassDef)) and n is not f.node:
                    raise Refused(n, "a function or a class inside another")
            f.scopes = Scopes(f.node.body, [a.arg for a in f.node.args.args], shared)
            f.shared = shared

    @staticmethod
    def _stored(s):
        for n in ast.walk(s):
            if isinstance(n, (ast.Assign, ast.AugAssign, ast.AnnAssign, ast.For)):
                for t in n.targets if isinstance(n, ast.Assign) else [n.target]:
                    yield from targets(t)
