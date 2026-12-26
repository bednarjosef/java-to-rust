"""What a Python program declares: its classes, functions and constants, with their types."""
import ast
import copy

from scopes import Refused, Scopes, inside, own, targets
from shapes import BOOL, INT, NONE

# The exceptions of the language, each with the one it extends. `messages` are those that raising
# by hand and by an operation can give.
EXCEPTIONS = {
    "Exception": None, "ArithmeticError": "Exception", "ZeroDivisionError": "ArithmeticError",
    "OverflowError": "ArithmeticError", "LookupError": "Exception", "IndexError": "LookupError",
    "KeyError": "LookupError", "ValueError": "Exception", "TypeError": "Exception",
    "RuntimeError": "Exception", "NotImplementedError": "RuntimeError", "RecursionError": "RuntimeError",
    "AssertionError": "Exception", "StopIteration": "Exception", "AttributeError": "Exception", "EOFError": "Exception",
    "OSError": "Exception", "FileNotFoundError": "OSError", "PermissionError": "OSError", "FileExistsError": "OSError",
    "TimeoutError": "OSError", "UnicodeDecodeError": "ValueError",
}
SPECIAL = {"__init__", "__str__", "__repr__", "__eq__", "__lt__", "__le__", "__gt__", "__ge__", "__hash__", "__len__",
           "__contains__", "__getitem__", "__setitem__", "__delitem__", "__add__", "__sub__", "__mul__", "__neg__",
           "__bool__", "__call__", "__truediv__", "__floordiv__", "__mod__", "__pow__", "__matmul__", "__abs__",
           "__radd__", "__rsub__", "__rmul__", "__iadd__", "__isub__", "__imul__", "__post_init__", "__iter__",
           "__next__", "__int__", "__float__", "__and__", "__or__", "__xor__", "__invert__", "__ne__", "__enter__",
           "__exit__"}
# The classes that Python has names for, of which a program can ask whether a value is one.
PLAIN = {"int": "int", "float": "float", "str": "str", "bool": "bool", "list": "list", "dict": "dict", "set": "set",
         "tuple": "tuple"}


def short(name):
    """What a name is called in its own module."""
    return name.rpartition(".")[2]


class Function:
    """A function of the program. One that is called with values of several types is read once for each
    of the places that call it: `path` says which it is."""

    def __init__(self, node, cls, kind, path=(), outer=None):
        self.node, self.cls, self.kind = node, cls, kind
        self.name = short(node.name)
        self.module = outer.module if outer else getattr(node, "module_name", "") or MODULE
        self.path, self.outer = path, outer
        self.params = []
        self.defaults = {}
        self.rest = None
        self.ret = None
        self.scopes = None
        self.property = False
        self.abstract = False
        # A `__next__` that has an end.
        self.stops = False
        self.overrides = None
        self.below = []
        # Of a function inside of another one: what it has from there, by name.
        self.captures = {}
        self.inner = {}
        # Another reading of it with the same types, which stands for this one.
        self.same = None
        self.number = 0

    @property
    def uid(self):
        outer = self.outer.uid if self.outer else ()
        return (*outer, self.owner, self.name, self.path)

    @property
    def core(self):
        copy = f"~{self.number}" if self.number else ""
        return f"{HOOKS.get(self.name, self.name)}/{len(self.params) + len(self.captures)}{copy}"

    @property
    def owner(self):
        return self.cls.core if self.cls else self.module

    @property
    def everything(self):
        """All that a call gives it: its parameters, and what it has from the function around it."""
        return [*self.params, *self.captures.items()]


HOOKS = {"__eq__": "equals", "__hash__": "hashCode", "__init__": "<init>", "__str__": "toString",
         "__repr__": "toString", "__len__": "len", "__contains__": "contains", "__getitem__": "get",
         "__setitem__": "set", "__add__": "add", "__sub__": "sub", "__mul__": "mul", "__neg__": "neg",
         "__bool__": "is_true", "__call__": "call", "__truediv__": "div", "__floordiv__": "floor_div",
         "__mod__": "rem", "__lt__": "less", "__le__": "at_most", "__gt__": "greater", "__ge__": "at_least", "__cmp__": "compareTo",
         "__pow__": "pow", "__matmul__": "matmul", "__abs__": "abs", "__iter__": "items", "__delitem__": "remove",
         "__radd__": "add_to", "__rsub__": "sub_from", "__rmul__": "mul_by", "__iadd__": "add_assign",
         "__isub__": "sub_assign", "__imul__": "mul_assign", "__next__": "next", "__int__": "to_int",
         "__float__": "to_float", "__and__": "and", "__or__": "or", "__xor__": "xor", "__invert__": "not",
         "__ne__": "differs", "__enter__": "enter", "__exit__": "exit"}
MODULE = "program"


def three_way(less):
    """`__lt__` as the comparison that says which of the two comes first: that of what `__lt__` compares."""
    this, other = (a.arg for a in less.args.args)
    body = [s for s in less.body if not (isinstance(s, ast.Expr) and isinstance(s.value, ast.Constant))]
    e = body[0].value if len(body) == 1 and isinstance(body[0], ast.Return) else None
    if isinstance(e, ast.Compare) and len(e.ops) == 1 and isinstance(e.ops[0], (ast.Lt, ast.Gt)):
        a, b = e.left, e.comparators[0]
        a, b = (a, b) if isinstance(e.ops[0], ast.Lt) else (b, a)
        both = isinstance(a, ast.Tuple) and isinstance(b, ast.Tuple) and len(a.elts) == len(b.elts)
        pairs = [(ast.unparse(x), ast.unparse(y)) for x, y in (zip(a.elts, b.elts) if both else [(a, b)])]
        lines = [f"if __compare__({x}, {y}) != 0: return __compare__({x}, {y})" for x, y in pairs[:-1]]
        lines.append("return __compare__({}, {})".format(*pairs[-1]))
    else:
        lines = [f"if {this} < {other}: return -1", f"if {other} < {this}: return 1", "return 0"]
    out = ast.parse(f"def __cmp__({this}, {other}):\n" + "\n".join(f"    {x}" for x in lines)).body[0]
    for n in ast.walk(out):
        if hasattr(n, "lineno"):
            ast.copy_location(n, less)
    return out


class Class:
    def __init__(self, name, node, base):
        self.name, self.node, self.base = name, node, base
        self.short = short(name)
        self.fields = {}
        self.methods = {}
        self.statics = {}
        self.kind = "class"
        self.data = None
        self.members = []
        self.abstract = False
        self.builtin = node is None
        # What an attribute of the class is in a new object, which can give it another value.
        self.initial = {}
        # The attributes of the class that a class below it has its own value of.
        self.varied = set()
        self.setters = {}
        # A tuple whose parts have names.
        self.tuple = False
        self.total = False
        # The names of its type parameters.
        self.variables = []
        # An enum whose members are numbers.
        self.whole = False
        self.program = None

    @property
    def core(self):
        return self.name

    def lineage(self):
        c = self
        while c is not None:
            yield c
            c = c.base

    def method(self, name):
        """The method that an object of the class has under this name, with its types known."""
        m = next((c.methods[name] for c in self.lineage() if name in c.methods), None)
        return self.program.ready(m) if m and self.program else m

    def field(self, name):
        return next((c for c in self.lineage() if name in c.fields), None)

    def static(self, name):
        return next((c for c in self.lineage() if name in c.statics), None)

    def extends(self, other):
        return any(c is other for c in self.lineage())

    @property
    def exception(self):
        return self.kind == "exception"


def stripped(tree):
    """The files, by their places in the program, of whose lines nobody sees the ends."""
    out = set()

    def bare(name, node):
        """Whether each `name` in the node is asked for something that the end of a line does not change."""
        fine = set()
        for n in ast.walk(node):
            if isinstance(n, ast.Call) and isinstance(n.func, ast.Attribute) and trims(n):
                fine.add(id(n.func.value))
            elif isinstance(n, ast.Call) and isinstance(n.func, ast.Name) and n.func.id in ("int", "float") and n.args:
                fine.add(id(n.args[0]))
            elif isinstance(n, ast.Compare) and len(n.ops) == 1 and isinstance(n.ops[0], (ast.In, ast.NotIn)) and whole(n.left):
                fine.add(id(n.comparators[0]))
        return all(id(n) in fine for n in ast.walk(node) if isinstance(n, ast.Name) and n.id == name)

    def whole(n):
        return isinstance(n, ast.Constant) and isinstance(n.value, str) and "\n" not in n.value

    def trims(n):
        if n.func.attr in ("strip", "rstrip", "split"):
            return not n.args or n.func.attr != "split" and isinstance(n.args[0], ast.Constant) and "\n" in str(n.args[0].value)
        return n.func.attr == "startswith" and n.args and whole(n.args[0])

    def walked(target, over, uses, body=None):
        if isinstance(over, ast.Call) and isinstance(over.func, ast.Name) and over.func.id == "enumerate" \
                and isinstance(target, ast.Tuple) and over.args:
            target, over = target.elts[1], over.args[0]
        if not isinstance(target, ast.Name):
            return
        for s in uses:
            if not bare(target.id, s.value if isinstance(s, ast.Assign) else s):
                return
            if isinstance(s, ast.Assign) and any(isinstance(t, ast.Name) and t.id == target.id for t in s.targets):
                break
        out.add(id(over))
    for n in ast.walk(tree):
        if isinstance(n, ast.For):
            walked(n.target, n.iter, n.body)
        elif isinstance(n, (ast.ListComp, ast.SetComp, ast.GeneratorExp, ast.DictComp)):
            parts = [n.key, n.value] if isinstance(n, ast.DictComp) else [n.elt]
            for i, g in enumerate(n.generators):
                walked(g.target, g.iter, [*g.ifs, *(x.iter for x in n.generators[i + 1:]), *parts])
        elif isinstance(n, ast.Call) and isinstance(n.func, ast.Attribute) and trims(n):
            out.add(id(n.func.value))
        elif isinstance(n, ast.Expr):
            out.add(id(n.value))
    return out


class Declared:
    """The classes and functions of the program, and the statements that it starts with."""

    def __init__(self, tree, types):
        self.types = types
        self.tree = tree
        self.classes = {}
        self.functions = {}
        self.imports = {}
        self.body = []
        self.globals = {}
        # The classes that stand for generators without an end, by the name of the function.
        self.endless = {}
        self.copies = {}
        self.parsers = {}
        # What the program tells its parser of the command line, once somebody asks.
        self.command = None
        # The exceptions that the program catches, and the lines of files that are only asked for without their ends.
        self.catches = {n.id for h in ast.walk(tree) if isinstance(h, ast.ExceptHandler) and h.type for n in ast.walk(h.type)
                        if isinstance(n, ast.Name)} | {"Exception" for h in ast.walk(tree)
                                                       if isinstance(h, ast.ExceptHandler) and h.type is None}
        self.stripped = stripped(tree)
        # The files of the modules and classes that are not in the first one.
        self.files = {}
        for s in tree.body:
            if getattr(s, "module_name", ""):
                self.files[s.module_name] = s.source.name
                if isinstance(s, ast.ClassDef):
                    self.files[s.name] = s.source.name
        # The types that the program gives a name: those that its annotations use.
        named = {n.id for a in ast.walk(tree) for x in ("annotation", "returns") if getattr(a, x, None) is not None
                 for n in ast.walk(getattr(a, x)) if isinstance(n, ast.Name)}
        self.aliases = {}
        # What `TypeVar` gives a name: any type, the same one in all of a function.
        self.variables = set()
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
                self.plain(s)
                self.functions[s.name] = Function(s, None, "static")
            elif isinstance(s, ast.Expr) and isinstance(s.value, ast.Constant):
                continue
            elif isinstance(s, ast.Assign) and isinstance(s.targets[0], ast.Name) and self.named_tuple(s):
                continue
            elif isinstance(s, ast.Assign) and isinstance(s.targets[0], ast.Name) and isinstance(s.value, ast.Call) \
                    and self.library(s.value.func) == "typing.TypeVar":
                self.variables.add(s.targets[0].id)
            elif isinstance(s, ast.Assign) and isinstance(s.targets[0], ast.Name) and s.targets[0].id in named:
                self.aliases[s.targets[0].id] = s.value
            else:
                self.body.append(s)
        for c in list(self.classes.values()):
            if c.node is not None:
                self.members(c)
        for c in self.classes.values():
            for name in c.statics:
                above = c.base.static(name) if c.base else None
                if above:
                    c.varied.add(name)
                    above.varied.add(name)
            for m in c.methods.values():
                above = c.base.method(m.name) if c.base else None
                m.overrides = above if above and m.name != "__init__" else None
                if m.overrides:
                    above.below.append(m)
        for c in self.classes.values():
            c.program = self

    @staticmethod
    def plain(s):
        if s.decorator_list:
            raise Refused(s.decorator_list[0], f"the decorator {ast.unparse(s.decorator_list[0])}")

    def exception(self, name, base):
        if name not in self.classes:
            c = Class(name, None, self.exception(base, EXCEPTIONS[base]) if base else None)
            c.kind = "exception"
            self.classes[name] = c
        return self.classes[name]

    def imported(self, s):
        if isinstance(s, ast.Import):
            for a in s.names:
                self.imports[a.asname or a.name.split(".")[0]] = (a.name if a.asname else a.name.split(".")[0], None)
        else:
            for a in s.names:
                if a.name == "*" or s.level:
                    raise Refused(s, f"the import {ast.unparse(s)}")
                self.imports[a.asname or a.name] = (s.module, a.name)

    def library(self, node):
        """The name in the standard library that `node` stands for: `math.sqrt`."""
        if hasattr(node, "library"):
            return node.library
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
        abstract = named = whole = False
        variables = []
        for b in s.bases:
            library = self.library(b)
            if library in ("enum.Enum", "enum.IntEnum"):
                whole = library == "enum.IntEnum"
                kind = "enum"
            elif library == "abc.ABC":
                abstract = True
            elif library == "typing.NamedTuple":
                named = True
            elif library == "typing.Protocol":
                abstract = True
            elif isinstance(b, ast.Subscript) and self.library(b.value) in ("typing.Generic", "typing.Protocol"):
                # What the variables stand for follows from how the program uses the class.
                abstract = abstract or self.library(b.value) == "typing.Protocol"
                variables = [ast.unparse(x) for x in (b.slice.elts if isinstance(b.slice, ast.Tuple) else [b.slice])]
            elif isinstance(b, ast.Name) and b.id == "object":
                continue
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
        c.kind, c.abstract, c.tuple, c.whole = kind, abstract, named, whole
        c.variables = variables
        if named:
            c.data = {"order": True, "frozen": True, "eq": True, "repr": True}
        if hasattr(s, "endless"):
            self.endless[s.endless] = c
        for d in s.decorator_list:
            call = d if isinstance(d, ast.Call) else None
            name = self.library(call.func if call else d)
            if name == "functools.total_ordering":
                c.total = True
                continue
            if name != "dataclasses.dataclass":
                raise Refused(d, f"the decorator {ast.unparse(d)}")
            c.data = {"order": False, "frozen": False, "eq": True, "repr": True}
            for k in call.keywords if call else []:
                if k.arg not in ("order", "frozen", "eq", "repr", "slots") or not isinstance(k.value, ast.Constant):
                    raise Refused(d, f"the option {k.arg} of dataclass")
                c.data[k.arg] = k.value.value
        self.classes[s.name] = c

    def named_tuple(self, s):
        """`Point = namedtuple("Point", "x y")`, as a class."""
        call = s.value
        if not isinstance(call, ast.Call) or self.library(call.func) != "collections.namedtuple":
            return False
        if len(call.args) != 2 or call.keywords or not isinstance(call.args[1], (ast.Constant, ast.List, ast.Tuple)):
            raise Refused(s, ast.unparse(call))
        fields = call.args[1]
        fields = fields.value.replace(",", " ").split() if isinstance(fields, ast.Constant) else [x.value for x in fields.elts]
        node = ast.copy_location(ast.ClassDef(s.targets[0].id, [], [], [], []), s)
        node.fields = fields
        c = self.classes[node.name] = Class(node.name, node, None)
        c.tuple = True
        c.data = {"order": True, "frozen": True, "eq": True, "repr": True}
        return True

    def members(self, c):
        key = c.name
        c.defaults = {}
        for name in getattr(c.node, "fields", []):
            c.fields[name] = self.types.new((key, name))
            c.defaults[name] = None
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
                if isinstance(s.value, ast.Name) and s.value.id in c.methods:
                    # `__rmul__ = __mul__`. What is found out about it is kept by its nodes, so that they
                    # stay the same when the program is read again.
                    if not hasattr(s, "again"):
                        s.again = copy.deepcopy(c.methods[s.value.id].node)
                        s.again.name = name
                    self.method(c, s.again)
                    continue
                if c.kind == "enum":
                    c.members.append((name, s.value))
                else:
                    c.statics[name] = (self.types.new((key, name)), s.value)
            else:
                raise Refused(s, "this statement in a class")
        for m in [*c.methods.values(), *c.setters.values()]:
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
        owner = c.static(name)
        if owner:
            # Each object has its own, which begins as that of the class.
            t, value = owner.statics.pop(name)
            owner.fields[name], owner.initial[name] = t, value
        m = c.method(name)
        return c.field(name) or m

    def method(self, c, s):
        if s.name.startswith("__") and s.name not in SPECIAL:
            raise Refused(s, f"the method {s.name}")
        kind, is_property, is_abstract = "instance", False, False
        for d in s.decorator_list:
            name = d.id if isinstance(d, ast.Name) else None
            if isinstance(d, ast.Attribute) and d.attr == "setter" and isinstance(d.value, ast.Name) and d.value.id == s.name:
                m = c.setters[s.name] = Function(s, c, "instance")
                m.name = f"set_{s.name}"
                return
            if name in ("staticmethod", "classmethod"):
                kind = "static" if name == "staticmethod" else "class"
            elif name == "property" or self.library(d) == "functools.cached_property":
                is_property = True
            elif self.library(d) == "abc.abstractmethod":
                is_abstract = True
                c.abstract = True
            else:
                raise Refused(d, f"the decorator {ast.unparse(d)}")
        if s.name in c.methods:
            raise Refused(s, f"a second method called {s.name}")
        stops = self.stopping(s) if s.name == "__next__" else False
        if s.name.startswith("__"):
            self.declining(s)
        m = Function(s, c, kind)
        m.property, m.abstract, m.stops = is_property, is_abstract, stops
        c.methods[s.name] = m
        if s.name == "__lt__" and kind == "instance" and len(s.args.args) == 2 and "__cmp__" not in c.methods:
            if not hasattr(s, "three_way"):
                s.three_way = three_way(s)
            c.methods["__cmp__"] = Function(s.three_way, c, "instance")

    @staticmethod
    def declining(s):
        """`return NotImplemented` leaves it to the other object, which knows no more: the two are not equal, or it is an error."""
        class Declines(ast.NodeTransformer):
            def visit_Return(self, n):
                if not (isinstance(n.value, ast.Name) and n.value.id == "NotImplemented"):
                    return n
                if s.name in ("__eq__", "__ne__"):
                    made = ast.Return(ast.Constant(s.name == "__ne__"))
                else:
                    made = ast.Raise(ast.Call(ast.Name("TypeError", ast.Load()), [ast.Constant(f"unsupported operand of {s.name}")], []))
                for m in ast.walk(made):
                    ast.copy_location(m, n)
                return made
        Declines().visit(s)

    @staticmethod
    def stopping(s):
        """A `__next__` that ends with StopIteration gives nothing instead; says whether it is one."""
        class Ends(ast.NodeTransformer):
            found = False

            def visit_Raise(self, n):
                if n.exc is None or ast.unparse(n.exc.func if isinstance(n.exc, ast.Call) else n.exc) != "StopIteration":
                    return n
                self.found = True
                return ast.copy_location(ast.Return(ast.copy_location(ast.Constant(None), n)), n)
        ends = Ends()
        ends.visit(s)
        if ends.found and s.returns is not None:
            s.returns = ast.copy_location(ast.BinOp(s.returns, ast.BitOr(), ast.copy_location(ast.Constant(None), s.returns)), s.returns)
        return ends.found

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
        if name in ("typing.Any", "object"):
            return types.new(key if key[-1] != "said" else (key, "any"))
        if name in ("typing.Self",):
            raise Refused(a, "the type Self; write the name of the class")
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
                if len(args) == 2 and isinstance(args[1], ast.Constant) and args[1].value is Ellipsis:
                    return types.round(types.new((key, "tuple of any"), "list", [self.annotation(args[0], (key, 0))]))
                return types.new((key, "tuple"), "tuple",
                                 [self.annotation(x, (key, i)) for i, x in enumerate(args)])
            arity = {"list": 1, "set": 1, "deque": 1, "dict": 2, "defaultdict": 2, "sequence": 1, "iterable": 1,
                     "mapping": 2, "counter": 1, "frozenset": 1, "abstractset": 1, "mutablemapping": 2, "ordereddict": 2,
                     "collection": 1, "mutablesequence": 1, "iterator": 1}.get(of)
            if arity == len(args):
                con = {"defaultdict": "dict", "sequence": "list", "iterable": "list", "mapping": "dict",
                       "counter": "dict", "frozenset": "set", "abstractset": "set", "mutablemapping": "dict",
                       "ordereddict": "dict", "collection": "list", "mutablesequence": "list", "iterator": "list"}.get(of, of)
                parts = [self.annotation(x, (key, i)) for i, x in enumerate(args)]
                t = types.new((key, con), con, parts + ([INT] if of == "counter" else []))
                if of in ("sequence", "iterable", "collection", "iterator"):
                    types.any_list(t)
                return t
            if of == "callable" and len(args) == 2 and isinstance(args[0], ast.List):
                parts = [self.annotation(x, (key, i)) for i, x in enumerate([*args[0].elts, args[1]])]
                return types.new((key, "fn"), "fn", parts)
            if isinstance(a.value, ast.Name) and a.value.id in self.classes:
                # What the class holds is the same for all of the program.
                c = self.classes[a.value.id]
                for v, x in zip(c.variables, args):
                    types.unify(types.new((c.name, "the type", v)), self.annotation(x, (key, v)), a)
                return types.new((key, "class", c.name), f"class:{c.name}")
        if name in ("list", "dict", "set"):
            return types.new((key, name), name, [types.new((key, i)) for i in range(2 if name == "dict" else 1)])
        if name in ("tuple", "typing.Callable"):
            return types.new((key, name))
        if name in self.variables:
            if isinstance(key[0], str) and key[0] in self.classes:
                return types.new((key[0], "the type", name))
            while isinstance(key[0], tuple) and isinstance(key[0][0], tuple):
                key = key[0]
            return types.new((key[0], "the type", name))
        raise Refused(a, f"the type {ast.unparse(a)}")

    def optional(self, a, key):
        inner = self.annotation(a, (key, "some"))
        return inner if self.types.con(inner) == "opt" else self.types.new((key, "opt"), "opt", [inner])

    def signature(self, f):
        """Finds the types of what a function takes and gives."""
        a = f.node.args
        if a.kwarg:
            raise Refused(f.node, f"the parameter **{a.kwarg.arg}")
        args = [*a.posonlyargs, *a.args]
        if f.kind in ("instance", "class"):
            args = args[1:]
        types, key = self.types, f.uid
        for p, d in [*zip(reversed(args), reversed(a.defaults)), *zip(a.kwonlyargs, a.kw_defaults)]:
            if d is not None:
                f.defaults[p.arg] = d
                if isinstance(d, ast.Constant) and d.value is None and not (p.annotation and self.takes_none(p.annotation)):
                    types.optional.add((key, p.arg))
        for p in [*args, *([a.vararg] if a.vararg else []), *a.kwonlyargs]:
            other = f.kind == "instance" and f.name in ("__eq__", "__lt__", "__le__", "__gt__", "__ge__", "__ne__", "__cmp__")
            if other:
                first = [c for c in f.cls.lineage() if f.name in c.methods][-1]
                t = types.new((key, p.arg, "class"), f"class:{first.name}")
            elif p.annotation is None:
                t = types.new((key, p.arg))
            elif (key, p.arg) in types.optional:
                t = types.new((key, p.arg))
                types.unify(types.arg(t), self.annotation(p.annotation, (key, p.arg, "said")), p)
            else:
                t = self.annotation(p.annotation, (key, p.arg))
            if p is a.vararg:
                f.rest = p.arg
                t = types.round(types.new((key, p.arg, "all"), "list", [t]))
            f.params.append((p.arg, t))
        f.named_only = {p.arg for p in a.kwonlyargs}
        if f.name == "__init__":
            f.ret = NONE
        elif f.node.returns is not None:
            f.ret = self.annotation(f.node.returns, (key, "return"))
        elif f.name in ("__str__", "__repr__"):
            f.ret = types.new((key, "return", "str"), "str")
        elif f.name in ("__len__", "__hash__", "__int__"):
            f.ret = INT
        elif f.name in ("__eq__", "__lt__", "__le__", "__gt__", "__ge__", "__contains__", "__bool__", "__ne__"):
            f.ret = BOOL
        elif any(isinstance(n, ast.Return) and n.value is not None for n in inside(f.node.body)) or f.abstract:
            f.ret = types.new((key, "return"))
        elif any(isinstance(n, ast.Return) and n.value is not None for g in f.below for n in inside(g.node.body)):
            # The classes below give a value where this one gives none, or fails.
            f.ret = types.new((key, "return"))
        else:
            f.ret = NONE
        if f.overrides:
            above = self.ready(f.overrides)
            if len(above.params) != len(f.params) or above.property != f.property:
                raise Refused(f.node, f"{f.name}, which takes other parameters than the method it overrides")
            for (_, x), (_, y) in zip(above.params, f.params):
                types.unify(x, y, f.node)
            if types.con(above.ret) in (None, types.con(f.ret)) or types.con(f.ret) is None:
                types.unify(above.ret, f.ret, f.node)
            elif types.con(above.ret) == "float" and types.con(f.ret) == "int":
                f.ret = above.ret

    def takes_none(self, a):
        text = ast.unparse(a)
        return "None" in text or "Optional" in text

    def ready(self, f):
        """The function, with its types and the places of its locals known."""
        if f.scopes is None:
            shared = {n for s in inside(f.node.body) if isinstance(s, ast.Global) for n in s.names}
            f.shared = shared
            names = own(f.node)
            here = {n.id for s in inside(f.node.body) for n in [s] if isinstance(n, ast.Name)} - names
            f.scopes = getattr(f.node, "scopes", None)
            if f.scopes is None:
                f.scopes = f.node.scopes = Scopes(f.node.body, [p for p in self.arguments_of(f.node)], shared | here)
            self.signature(f)
        return f

    @staticmethod
    def arguments_of(node):
        a = node.args
        return [p.arg for p in [*a.posonlyargs, *a.args, *([a.vararg] if a.vararg else []), *a.kwonlyargs]]

    def copy(self, f, path):
        """The reading of `f` for the call that `path` names."""
        key = (f.uid, path)
        if key not in self.copies:
            g = self.copies[key] = Function(f.node, f.cls, f.kind, path, f.outer)
            g.name, g.property = f.name, f.property
            g.of = f
        return self.copies[key]

    def all(self):
        yield from self.functions.values()
        for c in self.classes.values():
            yield from c.methods.values()
            yield from c.setters.values()

    def scopes(self):
        self.module_names = {n for s in self.body for n in self._stored(s)}
        for f in self.all():
            for n in ast.walk(f.node):
                if isinstance(n, ast.ClassDef):
                    raise Refused(n, "a class inside a function")

    @staticmethod
    def _stored(s):
        for n in ast.walk(s):
            if isinstance(n, (ast.Assign, ast.AugAssign, ast.AnnAssign, ast.For)):
                for t in n.targets if isinstance(n, ast.Assign) else [n.target]:
                    yield from targets(t)
            elif isinstance(n, ast.With):
                for i in n.items:
                    yield from targets(i.optional_vars)
