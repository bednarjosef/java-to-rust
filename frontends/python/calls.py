"""Calls: of the program's own functions and classes, and of what Python supplies."""
import ast
import re

from scopes import Refused
from shapes import BOOL, FLOAT, INT, NONE, T, show

BUILTINS = {"abs", "all", "any", "bool", "chr", "dict", "divmod", "enumerate", "filter", "float", "int", "isinstance",
            "len", "list", "map", "max", "min", "ord", "pow", "print", "range", "repr", "reversed", "round", "set",
            "sorted", "str", "sum", "tuple", "zip"}
# The expressions that make a container, whose type can come from the place that takes it.
HINTED = (ast.List, ast.Set, ast.Dict, ast.Tuple, ast.ListComp, ast.SetComp, ast.DictComp, ast.Call)
MATH = {"math.sqrt": "math.sqrt", "math.sin": "math.sin", "math.cos": "math.cos", "math.tan": "math.tan",
        "math.atan": "math.atan", "math.atan2": "math.atan2", "math.asin": "math.asin", "math.acos": "math.acos",
        "math.log": "math.log", "math.log10": "math.log10", "math.exp": "math.exp", "math.hypot": "math.hypot",
        "math.fabs": "math.abs", "math.radians": "math.to_radians", "math.degrees": "math.to_degrees"}
SPEC = re.compile(r"(?:(?P<fill>.)?(?P<align>[<>^=]))?(?P<sign>[-+ ])?(?P<alt>#)?(?P<zero>0)?(?P<width>\d+|\{\})?"
                  r"(?P<comma>[,_])?(?:\.(?P<places>\d+|\{\}))?(?P<kind>[bdefgosx%])?$")


class Calls:
    # ---- the program's own

    def is_builtin(self, node):
        return node.id in BUILTINS and node.id not in self.d.functions and getattr(node, "web", node.id) not in self.scope

    def invoke(self, e, m, args, node, direct=False):
        """A method of the program on the object `e`."""
        call = {"class": m.cls.core, "on": self.class_type(m.cls), "method": m.core, "recv": e, "args": args, "direct": direct, "targs": []}
        if not direct:
            call["on"] = e["t"]
            call["class"] = self.class_of(e).core
        return self.core(m.ret, {"Call": call})

    def call_function(self, f, args):
        return self.core(f.ret, {"Call": {"class": f.owner, "on": None, "method": f.core, "recv": None, "args": args,
                                          "direct": False, "targs": []}})

    def arguments(self, node, params, defaults, what):
        """The arguments of a call in the order of the parameters."""
        given = {}
        if len(node.args) > len(params):
            raise Refused(node, f"more arguments than {what} takes")
        order = []
        for a, (p, t) in zip(node.args, params):
            if isinstance(a, ast.Starred):
                raise Refused(a, "a * in a call")
            given[p] = self.expr_for(a, t, a)
            order.append(p)
        types = dict(params)
        for k in node.keywords:
            if k.arg is None:
                raise Refused(node, "a ** in a call")
            if k.arg not in types or k.arg in given:
                raise Refused(node, f"the argument {k.arg} of {what}")
            given[k.arg] = self.expr_for(k.value, types[k.arg], k.value)
            order.append(k.arg)
        sorted_ = [p for p, _ in params if p in given]
        if sorted_ != order and not all(self.simple(e) for e in given.values()):
            raise Refused(node, f"arguments of {what} that are not in the order of its parameters")
        out = []
        for p, t in params:
            if p not in given:
                d = defaults.get(p)
                if d is None:
                    raise Refused(node, f"a call of {what} without {p}")
                given[p] = self.default(d, t, node)
            out.append(self.again(given[p], t))
        return out

    def default(self, d, t, node):
        """A default value: it is made once in Python, so it must be one that nothing changes."""
        if isinstance(d, ast.Call) and self.d.library(d.func) == "dataclasses.field":
            d = self.made_by_field(d)
        elif isinstance(d, (ast.List, ast.Dict, ast.Set, ast.Call)):
            raise Refused(d, "a default value that can change")
        line = self.line
        e = self.expr_for(d, t, d)
        self.line = line
        return e

    def made_by_field(self, d):
        """What `field(default_factory=list)` puts into each object."""
        made = {k.arg: k.value for k in d.keywords}
        if set(made) == {"default"}:
            return made["default"]
        if set(made) != {"default_factory"}:
            raise Refused(d, f"the field {ast.unparse(d)}")
        key = ("factory", id(d))
        if key not in self.extra:
            f = made["default_factory"]
            self.extra[key] = f.body if isinstance(f, ast.Lambda) else ast.copy_location(ast.Call(f, [], []), d)
        return self.extra[key]

    def e_Call(self, node):
        e = self.called(node)
        return e if e is not None else self.null()

    def effect(self, node):
        """An expression whose value nobody asks for."""
        if isinstance(node, ast.Call):
            return self.called(node, effect=True)
        return self.expr(node)

    def called(self, node, effect=False):
        f = node.func
        if isinstance(f, ast.Name):
            web = getattr(f, "web", f.id)
            if web in self.scope:
                return self.call_value(self.expr(f), node)
            if f.id in self.d.functions:
                m = self.d.functions[f.id]
                return self.call_function(m, self.arguments(node, m.params, m.defaults, f.id))
            if f.id in self.d.classes:
                return self.construct(node, self.d.classes[f.id])
            library = self.d.library(f)
            if library:
                return self.library_call(library, node)
            if f.id in BUILTINS:
                if hasattr(self, "b_" + f.id):
                    return getattr(self, "b_" + f.id)(node)
                raise Refused(node, f"{f.id} that is not walked at once")
            raise Refused(node, f"the function {f.id}")
        if isinstance(f, ast.Attribute):
            library = self.d.library(f)
            if library:
                return self.library_call(library, node)
            return self.method_call(node, f, effect)
        return self.call_value(self.expr(f), node)

    def call_value(self, f, node):
        f = self.solid(f)
        if self.con(f) is None:
            return self.unknown(node)
        cls = self.class_of(f)
        if cls and cls.method("__call__"):
            m = cls.method("__call__")
            return self.invoke(f, m, self.arguments(node, m.params, m.defaults, "the object"), node)
        if self.con(f) != "fn":
            raise Refused(node, f"a call of {show(f['t'])}")
        *params, ret = self.types.find(f["t"]).args
        args = self.arguments(node, [(str(i), t) for i, t in enumerate(params)], {}, "the function")
        return self.op(ret, "call", f, *args)

    def construct(self, node, c):
        t = self.class_type(c)
        if c.kind == "enum":
            return self.enum_of(node, c)
        if c.exception and c.builtin:
            self.libraries.add(c.name)
            if len(node.args) > 1 or node.keywords:
                raise Refused(node, f"a {c.name} with several arguments")
            args = [self.exception_text(c, a) for a in node.args]
            return self.core(t, {"New": {"ctor": "library", "args": args}})
        if c.abstract and any(c.method(m.name).abstract for k in c.lineage() for m in k.methods.values()):
            raise Refused(node, f"an object of the abstract class {c.name}")
        if c.data is not None:
            params, defaults = self.data_fields(c)
            args = self.arguments(node, params, defaults, c.name)
            return self.core(t, {"New": {"ctor": f"<init>/{len(params)}", "args": args}})
        m = c.method("__init__")
        if m is None:
            if c.exception:
                if len(node.args) > 1 or node.keywords:
                    raise Refused(node, f"a {c.name} with several arguments")
                self.extra.setdefault(("ctors", c.name), set()).add(len(node.args))
                args = [self.exception_text(c, a) for a in node.args]
                return self.core(t, {"New": {"ctor": f"<init>/{len(args)}", "args": args}})
            return self.core(t, {"New": {"ctor": "<init>/0", "args": self.arguments(node, [], {}, c.name)}})
        args = self.arguments(node, m.params, m.defaults, c.name)
        if m.cls is not c:
            self.extra.setdefault(("ctors", c.name), set()).add(len(args))
        return self.core(t, {"New": {"ctor": m.core, "args": args}})

    def exception_text(self, c, a):
        """The message that `str` gives: that of a KeyError shows its key as the program writes it."""
        e = self.expr(a)
        return self.literal(e, a) if c.extends(self.d.classes["KeyError"]) else self.text(e, a)

    def data_fields(self, c):
        params, defaults = [], {}
        for k in reversed(list(c.lineage())):
            if k.data is None:
                raise Refused(c.node, f"a dataclass that extends {k.name}, which is none")
            params += [(f, t) for f, t in k.fields.items() if f in k.defaults and (f, t) not in params]
            defaults.update({f: v for f, v in k.defaults.items() if v is not None})
        return params, defaults

    def enum_of(self, node, c):
        value = self.expr(node.args[0])
        name = "of/1"
        self.extra.setdefault(("enums", c.name), True)
        t = self.class_type(c)
        c_type = c.fields.get("value")
        if c_type is None:
            return self.unknown(node)
        return self.core(t, {"Call": {"class": c.core, "on": None, "method": name, "recv": None,
                                      "args": [self.to(value, c_type, node)], "direct": False, "targs": []}})

    # ---- methods

    def method_call(self, node, f, effect):
        name = f.attr
        if isinstance(f.value, ast.Call) and isinstance(f.value.func, ast.Name) and f.value.func.id == "super":
            above = self.function.cls.base
            m = above and above.method(name)
            if name == "__init__":
                raise Refused(node, "a call of super().__init__ that is not where the constructor begins")
            if not m or m.abstract:
                raise Refused(node, f"super().{name}")
            this = self.this()
            return self.invoke({**this, "t": this["t"]}, m, self.arguments(node, m.params, m.defaults, name), node, direct=True)
        if isinstance(f.value, ast.Name) and f.value.id in self.d.classes and getattr(f.value, "web", f.value.id) not in self.scope:
            c = self.d.classes[f.value.id]
            m = c.method(name)
            if m and m.kind in ("static", "class"):
                return self.call_function(m, self.arguments(node, m.params, m.defaults, name))
            raise Refused(node, f"the call {ast.unparse(f)}")
        if isinstance(f.value, ast.Name) and self.function.kind == "class" and f.value.id == self.function.node.args.args[0].arg:
            m = self.function.cls.method(name)
            if m and m.kind in ("static", "class"):
                return self.call_function(m, self.arguments(node, m.params, m.defaults, name))
        e = self.solid(self.expr(f.value))
        c = self.con(e)
        if c is None:
            for a in node.args:
                if not isinstance(a, ast.Lambda):
                    self.expr(a)
            return self.unknown(node)
        cls = self.class_of(e)
        if cls:
            m = cls.method(name)
            if m is None:
                owner = cls.field(name)
                if owner:
                    return self.call_value(self.field(e, owner, name), node)
                raise Refused(node, f"the method {name} of {cls.name}")
            args = self.arguments(node, m.params, m.defaults, name)
            if m.kind != "instance":
                return self.call_function(m, args)
            return self.invoke(e, m, args, node)
        how = getattr(self, f"{c}_{name}", None)
        if how is None:
            raise Refused(node, f"the method {name} of a {c}")
        if node.keywords and name not in ("sort", "split"):
            raise Refused(node, f"named arguments of {name}")
        return how(e, node, effect)

    def one(self, node, n=1, most=None):
        if not n <= len(node.args) <= (most or n) or any(isinstance(a, ast.Starred) for a in node.args):
            raise Refused(node, f"{ast.unparse(node)}, with this number of arguments")
        return node.args

    def item(self, e, i=0):
        return self.types.find(e["t"]).args[i]

    def string(self, node):
        e = self.solid(self.expr(node))
        if self.con(e) not in ("str", None):
            raise Refused(node, f"{show(e['t'])} where a str belongs")
        return self.long(e)

    def long_type(self):
        t = T("str")
        t.long = True
        return t

    # ---- lists

    def list_append(self, e, node, effect):
        x, = self.one(node)
        return self.op(NONE, "list.push", e, self.expr_for(x, self.item(e), x))

    def list_extend(self, e, node, effect):
        x, = self.one(node)
        return self.extend(e, x, node)[0]["k"]["Expr"]

    def extend(self, e, x, node):
        over = self.stream_of(self.iterate(x), self.item(e), node)
        return [self.stmt({"Expr": self.op(BOOL, "add_all", e, self.bare(over))})]

    def list_pop(self, e, node, effect):
        args = self.one(node, 0, 1)
        if not args or isinstance(args[0], ast.UnaryOp) and ast.unparse(args[0]) == "-1":
            return self.op(self.item(e), "list.take_last", e)
        return self.op(self.item(e), "list.take_at", e, self.whole(args[0]))

    def list_insert(self, e, node, effect):
        i, x = self.one(node, 2)
        return self.op(NONE, "list.insert_near", e, self.whole(i), self.expr_for(x, self.item(e), x))

    def list_remove(self, e, node, effect):
        x, = self.one(node)
        return self.op(NONE, "list.take_out", e, self.expr_for(x, self.item(e), x))

    def list_index(self, e, node, effect):
        x, = self.one(node)
        return self.op(INT, "list.place_of", e, self.expr_for(x, self.item(e), x))

    def list_count(self, e, node, effect):
        x, = self.one(node)
        return self.op(INT, "list.frequency", e, self.expr_for(x, self.item(e), x))

    def list_clear(self, e, node, effect):
        self.one(node, 0)
        return self.op(NONE, "clear", e)

    def list_reverse(self, e, node, effect):
        self.one(node, 0)
        return self.op(NONE, "list.reverse", e)

    def list_copy(self, e, node, effect):
        self.one(node, 0)
        return self.op(e["t"], "list.copy", e)

    def list_sort(self, e, node, effect):
        by = self.order(node, node.keywords, self.item(e))
        return self.op(NONE, "list.sort_natural", e) if by is None else self.op(NONE, "list.sort", e, by)

    deque_extend, deque_clear, deque_count = list_extend, list_clear, list_count

    def deque_append(self, e, node, effect):
        x, = self.one(node)
        return self.op(NONE, "deque.push_back_value", e, self.expr_for(x, self.item(e), x))

    def deque_appendleft(self, e, node, effect):
        x, = self.one(node)
        return self.op(NONE, "deque.push_front", e, self.expr_for(x, self.item(e), x))

    def deque_popleft(self, e, node, effect):
        self.one(node, 0)
        return self.op(self.item(e), "deque.pop_front", e)

    def deque_pop(self, e, node, effect):
        self.one(node, 0)
        return self.op(self.item(e), "deque.pop_back", e)

    # ---- the orders of sorting

    def order(self, node, keywords, item):
        """The order that `key` and `reverse` give, or `None` for the elements' own."""
        by, reverse = None, False
        for k in keywords:
            if k.arg == "key":
                by = k.value
            elif k.arg == "reverse" and isinstance(k.value, ast.Constant):
                reverse = bool(k.value.value)
            else:
                raise Refused(node, f"the argument {k.arg} of {ast.unparse(node.func)}")
        compare = T("fn", [item, item, INT])
        if by is None or isinstance(by, ast.Constant) and by.value is None:
            self.ordered(item, node)
            return self.op(compare, "cmp.reversed", self.op(compare, "cmp.natural")) if reverse else None
        order = None
        for f, down in self.keys(by, item):
            self.ordered(self.types.find(f["t"]).args[-1], node)
            one = self.op(compare, "cmp.by", f)
            if down:
                one = self.op(compare, "cmp.reversed", one)
            order = one if order is None else self.op(compare, "cmp.then", order, one)
        return self.op(compare, "cmp.reversed", order) if reverse else order

    def as_lambda(self, f):
        """`len`, `str.lower` and `itemgetter(1)` as function values that are written out."""
        library = self.d.library(f.func) if isinstance(f, ast.Call) else None
        if isinstance(f, ast.Lambda) or ("lambda", id(f)) in self.extra:
            return self.extra.get(("lambda", id(f)), f)
        it = ast.Name("it", ast.Load())
        if library in ("operator.itemgetter", "operator.attrgetter") and f.args:
            parts = [ast.Subscript(it, a, ast.Load()) if library == "operator.itemgetter" else
                     ast.Attribute(it, a.value, ast.Load()) for a in f.args]
            body = parts[0] if len(parts) == 1 else ast.Tuple(parts, ast.Load())
        elif isinstance(f, ast.Attribute) and isinstance(f.value, ast.Name) and f.value.id == "str":
            body = ast.Call(ast.Attribute(it, f.attr, ast.Load()), [], [])
        else:
            body = ast.Call(f, [it], [])
        args = ast.arguments([], [ast.arg("it")], None, [], [], None, [])
        made = ast.Lambda(args, body)
        for n in ast.walk(made):
            if not hasattr(n, "lineno"):
                ast.copy_location(n, f)
        self.extra[("lambda", id(f))] = made
        return made

    def keys(self, by, item):
        """The keys that a key function compares one after the other, and which go down."""
        by = self.as_lambda(by)
        if isinstance(by, ast.Lambda) and isinstance(by.body, ast.Tuple) and len(by.args.args) == 1:
            parts = by.body.elts
        elif isinstance(by, ast.Lambda) and isinstance(by.body, ast.UnaryOp):
            parts = [by.body]
        else:
            yield self.lambda_(by, [item]), False
            return
        for i, p in enumerate(parts):
            down = isinstance(p, ast.UnaryOp) and isinstance(p.op, ast.USub)
            key = self.extra.setdefault((id(by), i), None)
            if key is None:
                key = ast.copy_location(ast.Lambda(by.args, p.operand if down else p), by)
                self.extra[(id(by), i)] = key
            yield self.lambda_(key, [item]), down

    def ordered(self, t, node):
        c = self.con(t)
        cls = self.class_of({"t": t})
        if cls and not (cls.method("__lt__") or cls.data and cls.data["order"]) or c in ("dict", "set", "opt", "fn"):
            raise Refused(node, f"an order of {show(t)}")
        if c in ("tuple", "list"):
            for a in self.types.find(t).args:
                self.ordered(a, node)

    # ---- dicts and sets

    def dict_get(self, e, node, effect):
        args = self.one(node, 1, 2)
        k = self.expr_for(args[0], self.item(e), node)
        value = self.item(e, 1)
        if len(args) == 1:
            t = self.new(node, "opt", "opt", [value]) if self.con(value) != "opt" else value
            return self.op(t, "map.get", e, k)
        if isinstance(args[1], HINTED):
            self.hints[id(args[1])] = value
        other = self.expr(args[1])
        if self.con(other) == "none":
            t = self.new(node, "opt", "opt", [value]) if self.con(value) != "opt" else value
            return self.op(t, "map.get", e, k)
        return self.op(value, "map.get_or", e, k, self.to(other, value, args[1]))

    def dict_most_common(self, e, node, effect):
        if not self.is_counter(e):
            raise Refused(node, "the method most_common of a dict")
        n = self.one(node, 0, 1)
        pair = self.new(node, "pair", "tuple", [self.item(e), INT])
        streamed = self.stream_type(node, pair)
        entries = self.op(streamed, "stream", self.op(T("set", [pair]), "map.entries", e))
        by = self.function_core([("it", pair)], self.part(self.local("it", pair), 1, "n"))
        compare = T("fn", [pair, pair, INT])
        s = self.op(streamed, "stream.sorted_by", entries, self.op(compare, "cmp.reversed", self.op(compare, "cmp.by", by)))
        if n:
            s = self.op(streamed, "stream.limit", s, self.op(INT, "math.max", self.whole(n[0]), self.int(0)))
        return self.collect(s, "into.list", self.new(node, "list", "list", [pair]), node)

    def dict_pop(self, e, node, effect):
        args = self.one(node, 1, 2)
        k = self.expr_for(args[0], self.item(e), node)
        value = self.item(e, 1)
        if len(args) == 1:
            return self.op(value, "map.take", e, k)
        t = self.new(node, "opt", "opt", [value])
        gone = self.op(t, "map.remove", e, k)
        if effect:
            return gone
        if isinstance(args[1], HINTED):
            self.hints[id(args[1])] = value
        other = self.expr(args[1])
        if self.con(other) == "none":
            return gone
        return self.op(value, "or_else", gone, self.to(other, value, args[1]))

    def dict_setdefault(self, e, node, effect):
        k, v = self.one(node, 2)
        key, value = self.types.find(e["t"]).args
        fn = self.function_core([(self.fresh("key"), key)], self.expr_for(v, value, node))
        return self.op(value, "map.compute_if_absent", e, self.expr_for(k, key, node), fn)

    def dict_update(self, e, node, effect):
        x, = self.one(node)
        other = self.expr(x)
        self.types.unify(e["t"], other["t"], node)
        return self.op(NONE, "map.put_all", e, other)

    def dict_copy(self, e, node, effect):
        self.one(node, 0)
        return self.op(e["t"], "map.copy_linked", e)

    def dict_clear(self, e, node, effect):
        self.one(node, 0)
        return self.op(NONE, "clear", e)

    def dict_keys(self, e, node, effect):
        raise Refused(node, "a view of a dict that is kept; use a list")

    dict_values = dict_items = dict_keys

    def set_add(self, e, node, effect):
        x, = self.one(node)
        return self.op(BOOL if effect else NONE, "set.add", e, self.expr_for(x, self.item(e), x))

    def set_discard(self, e, node, effect):
        x, = self.one(node)
        return self.op(BOOL, "set.remove", e, self.expr_for(x, self.item(e), x))

    def set_remove(self, e, node, effect):
        x, = self.one(node)
        return self.op(NONE, "set.take_out", e, self.expr_for(x, self.item(e), x))

    def set_clear(self, e, node, effect):
        self.one(node, 0)
        return self.op(NONE, "clear", e)

    def set_copy(self, e, node, effect):
        self.one(node, 0)
        return self.op(e["t"], "set.copy_hash", e)

    def set_update(self, e, node, effect):
        return self.list_extend(e, node, effect)

    def _set(name):
        def how(self, e, node, effect):
            x, = self.one(node)
            other = self.solid(self.expr(x))
            if self.con(other) != "set":
                raise Refused(node, f"{ast.unparse(node)} with something other than a set")
            self.types.unify(e["t"], other["t"], node)
            return self.op(BOOL if name in ("set.within", "set.apart") else e["t"], name, e, other)
        return how

    set_union, set_intersection, set_difference = _set("set.union"), _set("set.common"), _set("set.without")
    set_symmetric_difference, set_issubset, set_isdisjoint = _set("set.either"), _set("set.within"), _set("set.apart")

    # ---- texts

    def is_ascii(self, node):
        if not self.d.ascii:
            raise Refused(node, f"{ast.unparse(node.func)} in a program with characters outside of ASCII")

    def _text(name, arity=0):
        def how(self, e, node, effect):
            args = [self.string(a) for a in self.one(node, arity)]
            return self.op(self.long_type(), name, self.long(e), *args)
        return how

    def _case(name):
        def how(self, e, node, effect):
            self.one(node, 0)
            self.is_ascii(node)
            if self.types.is_char(e["t"]):
                t = T("str")
                t.single = True
                return self.op(t, f"char.{name}", self.character(e))
            return self.op(self.long_type(), f"str.{name}", self.long(e))
        return how

    str_upper, str_lower = _case("upper"), _case("lower")
    str_replace = _text("str.replace", 2)

    def _strip(name):
        def how(self, e, node, effect):
            return self.op(self.long_type(), name, self.long(e), *map(self.string, self.one(node, 0, 1)))
        return how

    str_strip, str_lstrip, str_rstrip = _strip("str.strip"), _strip("str.strip_start"), _strip("str.strip_end")

    def _test(name):
        def how(self, e, node, effect):
            x, = self.one(node)
            if isinstance(x, ast.Tuple):
                raise Refused(node, f"{ast.unparse(node)} with several texts")
            return self.op(BOOL, name, self.long(e), self.character(self.solid(self.expr(x))))
        return how

    str_startswith, str_endswith = _test("str.starts_with"), _test("str.ends_with")

    def str_find(self, e, node, effect):
        x, = self.one(node)
        return self.op(INT, "str.index_of", self.long(e), self.character(self.solid(self.expr(x))))

    def str_index(self, e, node, effect):
        x, = self.one(node)
        return self.op(INT, "str.place_of", self.long(e), self.character(self.solid(self.expr(x))))

    def str_count(self, e, node, effect):
        x, = self.one(node)
        return self.op(INT, "str.occurrences", self.long(e), self.character(self.solid(self.expr(x))))

    def str_split(self, e, node, effect):
        args = self.one(node, 0, 2)
        most = next((k.value for k in node.keywords if k.arg == "maxsplit"), args[1] if len(args) > 1 else None)
        if len(node.keywords) > (most is not None and len(args) < 2) or most is not None and not args:
            raise Refused(node, ast.unparse(node))
        t = self.new(node, "words", "list", [self.new(node, "word", "str")])
        self.types.find(self.item({"t": t})).long = True
        if not args:
            return self.op(t, "str.words", self.long(e))
        most = [] if most is None else [self.whole(most)]
        return self.op(t, "str.split_all", self.long(e), self.character(self.solid(self.expr(args[0]))), *most)

    def str_splitlines(self, e, node, effect):
        self.one(node, 0)
        self.is_ascii(node)
        t = self.new(node, "lines", "list", [self.new(node, "line", "str")])
        self.types.find(self.item({"t": t})).long = True
        return self.op(t, "str.lines", self.long(e))

    def str_join(self, e, node, effect):
        x, = self.one(node)
        s = self.iterate(x)
        if self.con(self.item(s)) not in ("str", None):
            raise Refused(node, f"join of {show(self.item(s))}")
        return self.op(self.long_type(), "stream.collect", s,
                       self.op(T("collector", [self.item(s), self.long_type()]), "into.text", self.long(e)))

    def _class(name):
        def how(self, e, node, effect):
            self.one(node, 0)
            self.is_ascii(node)
            if self.types.is_char(e["t"]):
                return self.op(BOOL, f"char.is_{name}", self.character(e))
            if name in ("upper", "lower"):
                raise Refused(node, f"{ast.unparse(node)} on more than one character")
            char = T("str")
            char.single = True
            e = self.long(e)
            if not self.simple(e):
                e = self.temporary("text", e)
            there = self.negate(self.op(BOOL, "str.is_empty", e))
            s = self.op(T("stream", [char]), "stream", self.op(T("list", [char]), "str.chars", e))
            p = f"c#a{self.number_of(node)}"
            test = self.function_core([(p, char)], self.op(BOOL, f"char.is_{name}", self.local(p, char)))
            return self.logic(True, there, self.op(BOOL, "stream.all", s, test))
        return how

    str_isdigit = str_isdecimal = str_isnumeric = _class("digit")
    str_isalpha, str_isalnum, str_isspace = _class("letter"), _class("letter_or_digit"), _class("space")
    str_isupper, str_islower = _class("upper"), _class("lower")

    def _justify(align):
        def how(self, e, node, effect):
            args = self.one(node, 1, 2)
            fill = " "
            if len(args) == 2:
                if not (isinstance(args[1], ast.Constant) and isinstance(args[1].value, str)):
                    raise Refused(node, "a fill that is not a constant")
                fill = args[1].value
            return self.op(self.long_type(), "text.laid_out", self.long(e), self.word(fill), self.word(align), self.word(""),
                           self.whole(args[0]), self.null(), self.word(""))
        return how

    str_ljust, str_rjust, str_center = _justify("<"), _justify(">"), _justify("^")

    def str_zfill(self, e, node, effect):
        n, = self.one(node)
        return self.op(self.long_type(), "str.zero_filled", self.long(e), self.whole(n))

    def str_title(self, e, node, effect):
        self.one(node, 0)
        self.is_ascii(node)
        return self.op(self.long_type(), "str.title", self.long(e))

    def str_capitalize(self, e, node, effect):
        self.one(node, 0)
        self.is_ascii(node)
        return self.op(self.long_type(), "str.capitalized", self.long(e))

    def laid_out(self, e, spec, inner, node):
        """`f"{e:spec}"`."""
        m = SPEC.match(spec)
        if m is None or m["alt"] or m["sign"] == " " or m["align"] == "=" or m["comma"] == "_":
            raise Refused(node, f"the format {spec!r}")
        inner = list(inner)
        width = None if m["width"] is None else inner.pop(0) if m["width"] == "{}" else self.int(int(m["width"]))
        places = None if m["places"] is None else inner.pop(0) if m["places"] == "{}" else self.int(int(m["places"]))
        kind = m["kind"] or ""
        e = self.solid(e)
        c = self.con(e)
        if c == "bool":
            if spec:
                raise Refused(node, f"the format {spec!r} of a bool")
        elif c == "str":
            if kind not in ("", "s") or places or m["comma"] or m["sign"] or m["zero"]:
                raise Refused(node, f"the format {spec!r} of a str")
            kind, e = "", self.long(e)
        elif c == "int":
            if kind in ("f", "e", "%", "g"):
                e = self.float(e, node)
            elif places or kind not in ("", "d", "x", "b", "o"):
                raise Refused(node, f"the format {spec!r} of an int")
            kind = "" if kind == "d" else kind
        elif c == "float":
            if kind not in ("", "f", "e", "%") or kind == "" and (places or m["comma"]):
                raise Refused(node, f"the format {spec!r} of a float")
        else:
            raise Refused(node, f"the format {spec!r} of {show(e['t'])}")
        if kind == "g":
            raise Refused(node, f"the format {spec!r}")
        if kind in ("f", "e", "%") and places is None:
            places = self.int(6)
        flags = ("+" if m["sign"] == "+" else "") + ("0" if m["zero"] and not m["align"] else "") + ("," if m["comma"] else "")
        align = m["align"] or ("" if width is None else "<" if c == "str" else ">")
        return self.op(self.long_type(), "text.laid_out", e, self.word(m["fill"] or " "), self.word(align), self.word(flags),
                       width or self.null(), places or self.null(), self.word(kind))

    # ---- the functions of Python

    def b_print(self, node):
        sep, end = self.str(" "), self.str("\n")
        for k in node.keywords:
            if k.arg == "sep":
                sep = self.string(k.value)
            elif k.arg == "end":
                end = self.string(k.value)
            else:
                raise Refused(node, f"the argument {k.arg} of print")
        parts = []
        for i, a in enumerate(node.args):
            if i:
                parts.append(sep)
            if isinstance(a, ast.Starred):
                s = self.iterate(a.value)
                item = self.item(s)
                p = f"it#p{self.number_of(a)}"
                texts = s if self.con(item) == "str" else self.op(
                    self.stream_type(a, self.new(a, "text", "str")), "stream.map", s,
                    self.function_core([(p, item)], self.text(self.local(p, item), a)))
                parts.append(self.op(self.long_type(), "stream.collect", texts, self.op(
                    T("collector", [self.item(texts), self.long_type()]), "into.text", sep)))
            else:
                parts.append(self.text(self.expr(a), a))
        if end["k"] == {"Str": "\n"}:
            return self.op(NONE, "out.println", *([self.concat(parts)] if parts else []))
        if end["k"] != {"Str": ""}:
            parts.append(end)
        return self.op(NONE, "out.print", self.concat(parts))

    def b_len(self, node):
        x, = self.one(node)
        e = self.solid(self.expr(x))
        c = self.con(e)
        if c == "str":
            return self.op(INT, "str.len", self.long(e))
        if c in ("list", "dict", "set", "deque", None):
            return self.op(INT, "len", e)
        if c == "tuple":
            return self.int(len(self.types.find(e["t"]).args))
        cls = self.class_of(e)
        if cls and cls.method("__len__"):
            return self.invoke(e, cls.method("__len__"), [], node)
        raise Refused(node, f"the length of {show(e['t'])}")

    def b_str(self, node):
        x, = self.one(node)
        return self.text(self.expr(x), node)

    def b_repr(self, node):
        x, = self.one(node)
        return self.literal(self.expr(x), node)

    def b_bool(self, node):
        x, = self.one(node)
        return self.truth(x)

    def b_int(self, node):
        x, = self.one(node)
        e = self.solid(self.expr(x))
        c = self.con(e)
        if c == "str":
            return self.op(INT, "int.parse", self.op(self.long_type(), "str.strip", self.long(e)))
        return self.cut(e) if c == "float" else self.number(e, node)

    def cut(self, e):
        """The float without its fraction, as an int."""
        return self.core(INT, {"Cast": e})

    def b_float(self, node):
        x, = self.one(node)
        e = self.solid(self.expr(x))
        if self.con(e) == "str":
            if isinstance(e["k"], dict) and "Str" in e["k"]:
                v = e["k"]["Str"].strip().lower().lstrip("+-")
                if v in ("inf", "infinity"):
                    return self.core(FLOAT, {"Float": ("-" if "-" in e["k"]["Str"] else "") + "Infinity"})
                raise Refused(node, f"float({e['k']['Str']!r})")
            return self.op(FLOAT, "float.parse", self.op(self.long_type(), "str.strip", self.long(e)))
        return self.float(e, node)

    def b_abs(self, node):
        x, = self.one(node)
        e = self.number(self.expr(x), node)
        return self.op(e["t"], "math.abs", e)

    def b_ord(self, node):
        x, = self.one(node)
        e = self.solid(self.expr(x))
        if not self.types.is_char(e["t"]) and self.con(e) is not None:
            if self.last:
                raise Refused(node, "ord of a text that can be longer than a character")
            return self.unknown(node)
        return self.core(INT, {"Cast": self.character(e)})

    def b_chr(self, node):
        x, = self.one(node)
        t = T("str")
        t.single = True
        return self.op(t, "char.of_code", self.whole(x))

    def b_round(self, node):
        args = self.one(node, 1, 2)
        e = self.number(self.expr(args[0]), node)
        if self.con(e) == "int":
            if len(args) == 1:
                return e
            raise Refused(node, "round of an int to some places")
        if len(args) == 1:
            return self.cut(self.op(FLOAT, "math.rint", e))
        places = self.whole(args[1])["k"]
        if not (isinstance(places, dict) and 0 <= places.get("Int", -1) < 16):
            raise Refused(node, "round to a number of places that is not a constant")
        scale = self.core(FLOAT, {"Float": f"{10 ** places['Int']}.0"})
        whole = self.op(FLOAT, "math.rint", self.binary("Mul", e, scale, FLOAT))
        return self.binary("Div", whole, scale, FLOAT)

    def b_pow(self, node):
        args = self.one(node, 2, 3)
        if len(args) == 2:
            return self.arithmetic(ast.Pow(), self.expr(args[0]), self.expr(args[1]), node)
        return self.op(INT, "int.power_mod", *(self.whole(a) for a in args))

    def b_divmod(self, node):
        l, r = (self.whole(a) for a in self.one(node, 2))
        if not (self.simple(l) and self.simple(r)):
            raise Refused(node, "divmod of values that are computed; put them in variables")
        t = self.new(node, "both", "tuple", [INT, INT])
        return self.op(t, "tuple.new", self.op(INT, "math.floor_div", l, r), self.op(INT, "math.floor_mod", l, r))

    def b_isinstance(self, node):
        x, c = self.one(node, 2)
        e = self.expr(x)
        classes = c.elts if isinstance(c, ast.Tuple) else [c]
        out = None
        for k in classes:
            cls = self.d.classes.get(k.id) if isinstance(k, ast.Name) else None
            if cls is None or self.class_of(self.solid(e)) is None and self.con(e) is not None:
                raise Refused(node, ast.unparse(node))
            if out is not None and not self.simple(e):
                raise Refused(node, "isinstance of a value that is computed; put it in a variable")
            one = self.core(BOOL, {"Is": {"e": e, "class": self.class_type(cls)}})
            out = one if out is None else self.logic(False, out, one)
        return out

    def _extreme(which):
        def how(self, node):
            if len(node.args) > 1:
                if node.keywords:
                    raise Refused(node, f"{which} of several values with a key")
                values = [self.solid(self.expr(a)) for a in node.args]
                if all(self.con(v) in ("int", "bool", None) for v in values):
                    values = [self.number(v, node) for v in values]
                elif {self.con(v) for v in values} <= {"int", "float"}:
                    values = [self.float(v, node) for v in values]
                else:
                    raise Refused(node, f"the {which} of these values")
                out = values[0]
                for v in values[1:]:
                    out = self.op(v["t"], f"math.{which}", out, v)
                return out
            s = self.iterate(self.one(node)[0])
            item = self.item(s)
            other = next((k.value for k in node.keywords if k.arg == "default"), None)
            by = self.order(node, [k for k in node.keywords if k.arg != "default"], item)
            t = self.new(node, "found", "opt", [item])
            found = self.op(t, f"stream.{which}", s) if by is None else self.op(t, f"stream.{which}_by", s, by)
            if other is None:
                return self.op(item, "or_empty", found, self.word(f"{which}() iterable argument is empty"))
            if self.con(self.expr(other)) == "none":
                return found
            return self.op(item, "or_else", found, self.expr_for(other, item, node))
        return how

    b_max, b_min = _extreme("max"), _extreme("min")

    def b_sum(self, node):
        args = self.one(node, 1, 2)
        s = self.iterate(args[0])
        c = self.con(self.item(s))
        if c == "bool":
            p = f"it#s{self.number_of(node)}"
            if isinstance(args[0], ast.GeneratorExp):
                k = s["k"]["Op"][1]
                s = self.op(k[0]["t"], "stream.filter", *k) if s["k"]["Op"][0] == "stream.map" else s
                if s["k"]["Op"][0] != "stream.filter":
                    raise Refused(node, "this sum of bools")
            else:
                s = self.op(s["t"], "stream.filter", s, self.function_core([(p, BOOL)], self.local(p, BOOL)))
            total = self.op(INT, "stream.count", s)
        elif c in ("int", "float", None):
            total = self.op(FLOAT if c == "float" else INT, "stream.sum", s)
        else:
            raise Refused(node, f"the sum of {show(self.item(s))}")
        if len(args) == 1:
            return total
        first = self.number(self.expr(args[1]), node)
        k = first["k"]
        if isinstance(k, dict) and (k.get("Int") == 0 or k.get("Float") == "0.0"):
            return total
        return self.arithmetic(ast.Add(), first, total, node)

    def _quantified(which):
        def how(self, node):
            x, = self.one(node)
            if isinstance(x, ast.GeneratorExp):
                saved = dict(self.scope)
                s, name, t = self.generated(x, x.generators, [x.elt, x.elt]) if len(x.generators) == 1 else (None, None, None)
                if s is None:
                    raise Refused(node, f"{which} over two loops")
                test = self.function_core([(name, t)], self.truth(x.elt))
                self.scope = saved
                return self.op(BOOL, f"stream.{which}", s, test)
            s = self.iterate(x)
            p = f"it#q{self.number_of(node)}"
            item = self.item(s)
            return self.op(BOOL, f"stream.{which}", s, self.function_core([(p, item)], self.is_true(self.local(p, item), node)))
        return how

    b_all, b_any = _quantified("all"), _quantified("any")

    def b_list(self, node):
        args = self.one(node, 0, 1)
        t = self.container(node, "list", ["item"])
        if not args:
            return self.op(t, "list.new")
        s = self.stream_of(self.iterate(args[0]), self.item({"t": t}), node)
        of = self.bare(s)
        if self.con(of) == "list" and of is not s and isinstance(of["k"], dict) \
                and not ("Op" in of["k"] and of["k"]["Op"][0].startswith(("map.", "str.", "enum."))):
            return self.op(t, "list.copy", of)
        return self.collect(s, "into.list", t, node)

    def b_set(self, node):
        args = self.one(node, 0, 1)
        t = self.container(node, "set", ["item"])
        if not args:
            return self.op(t, "set.new_hash")
        return self.collect(self.stream_of(self.iterate(args[0]), self.item({"t": t}), node), "into.set", t, node)

    def b_dict(self, node):
        args = self.one(node, 0, 1)
        t = self.container(node, "dict", ["key", "value"])
        self.types.find(t).plain = True
        if not args:
            return self.op(t, "map.new_linked")
        of = self.expr(args[0])
        if self.con(of) == "dict":
            for a, b in zip(self.types.find(of["t"]).args, self.types.find(t).args):
                self.types.unify(a, b, node)
            return self.op(t, "map.copy_linked", of)
        if self.con(of) is None:
            return self.unknown(node)
        raise Refused(node, f"a dict of {show(of['t'])}")

    def b_sorted(self, node):
        args = self.one(node)
        s = self.iterate(args[0])
        item = self.item(s)
        by = self.order(node, node.keywords, item)
        s = self.op(s["t"], "stream.sorted", s) if by is None else self.op(s["t"], "stream.sorted_by", s, by)
        t = self.container(node, "list", ["item"])
        return self.collect(self.stream_of(s, self.item({"t": t}), node), "into.list", t, node)

    # ---- what is only walked

    def s_range(self, node):
        low, high, step = self.range(node)
        s = self.op(self.stream_type(node, INT), "stream.range", low, high)
        if step == 1:
            return s
        by = self.int(step) if isinstance(step, int) else step
        return self.op(self.stream_type(node, INT), "stream.range_by", low, high, by)

    def s_enumerate(self, node):
        args = node.args
        start = self.whole(args[1]) if len(args) > 1 else next((self.whole(k.value) for k in node.keywords), self.int(0))
        s = self.iterate(args[0])
        item = self.new(node, "counted", "tuple", [INT, self.item(s)])
        return self.op(self.stream_type(node, item), "stream.counted", s, start)

    def s_zip(self, node):
        if len(node.args) != 2 or node.keywords:
            raise Refused(node, "a zip of something other than two")
        a, b = (self.iterate(x) for x in node.args)
        item = self.new(node, "both", "tuple", [self.item(a), self.item(b)])
        return self.op(self.stream_type(node, item), "stream.zip", a, b)

    def s_reversed(self, node):
        x, = self.one(node)
        if self.is_range(x):
            low, high, step = self.range(x)
            if step == 1:
                s = self.op(self.stream_type(x, INT), "stream.range", low, high)
                return self.op(s["t"], "stream.reversed", s)
        s = self.iterate(x)
        return self.op(s["t"], "stream.reversed", s)

    def s_map(self, node):
        f, x = self.one(node, 2)
        s = self.iterate(x)
        p = f"it#m{self.number_of(node)}"
        t = self.item(s)
        if isinstance(f, ast.Lambda):
            fn = self.lambda_(f, [t])
        else:
            made = self.applied(f, self.local(p, t), node)
            fn = self.function_core([(p, t)], made)
        item = self.types.find(fn["t"]).args[-1]
        return self.op(self.stream_type(node, item), "stream.map", s, fn)

    def applied(self, f, x, node):
        """A function that is named, on the one value `x`."""
        name = "it#given"
        self.scope[name] = lambda: x
        given = ast.copy_location(ast.Name(name, ast.Load()), node)
        call = ast.copy_location(ast.Call(f, [given], []), node)
        out = self.expr(call)
        del self.scope[name]
        return out

    def s_filter(self, node):
        f, x = self.one(node, 2)
        s = self.iterate(x)
        return self.op(s["t"], "stream.filter", s, self.lambda_(f, [self.item(s)]))

    # ---- the standard library

    def library_call(self, name, node):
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
            args = self.one(node, 0, 1)
            return self.op(NONE, "sys.exit", self.whole(args[0]) if args else self.int(0))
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
