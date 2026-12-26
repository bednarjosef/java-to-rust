"""`with` over objects of the program's own classes and over functions with `@contextmanager`, as the statements that
it runs. What a file does in a `with` is not decided here.
"""
import ast
import copy

from plain import fresh, like
from scopes import Refused, inside


def managed(tree):
    """The program without such a `with`."""
    classes = {c.name: c for c in tree.body if isinstance(c, ast.ClassDef)}
    managers = {n: c for n, c in classes.items() if method(c, "__enter__", classes) and method(c, "__exit__", classes)}
    ways = {f.name: f for f in tree.body if isinstance(f, ast.FunctionDef) and any(
        ast.unparse(d).split(".")[-1] == "contextmanager" for d in f.decorator_list)}
    if managers or ways:
        plain = {id(m): m for c in managers.values() for m in (method(c, "__enter__", classes), method(c, "__exit__", classes))}
        for m in plain.values():
            leaves(m) if m.name == "__exit__" else enters(m)
        for f in [f for f in ast.walk(tree) if isinstance(f, ast.FunctionDef) and f not in ways.values()]:
            Withs(managers, ways, classes, f).visit(f)
        main = Withs(managers, ways, classes, tree)
        tree.body = [s for old in tree.body if old not in ways.values()
                     for s in (main.one(old) if not isinstance(old, (ast.FunctionDef, ast.ClassDef)) else [old])]
        ast.fix_missing_locations(tree)
    return tree


def method(c, name, classes):
    while c is not None:
        for s in c.body:
            if isinstance(s, ast.FunctionDef) and s.name == name:
                return s
        c = next((classes[b.id] for b in c.bases if isinstance(b, ast.Name) and b.id in classes), None)
    return None


def leaves(m):
    """`__exit__` without what it is told of an exception, which it has to let pass."""
    a = m.args
    told = {x.arg for x in (*a.args[1:], *a.kwonlyargs, *([a.vararg] if a.vararg else []))}
    used = next((n for s in m.body for n in ast.walk(s) if isinstance(n, ast.Name) and n.id in told), None)
    if used is not None:
        raise Refused(used, "an __exit__ that asks for the exception")
    for r in [n for n in inside(m.body) if isinstance(n, ast.Return)]:
        if r.value is not None and not (isinstance(r.value, ast.Constant) and not r.value.value):
            raise Refused(r, "an __exit__ that stops an exception")
        r.value = None
    m.args, m.returns = ast.arguments([], a.args[:1], None, [], [], None, []), None
    ended(m)


def enters(m):
    """`__enter__` that gives the object itself gives nothing here: who calls it has the object."""
    this = m.args.args[0].arg
    all_ = [n for n in inside(m.body) if isinstance(n, ast.Return)]
    m.itself = bool(all_) and all(isinstance(r.value, ast.Name) and r.value.id == this for r in all_)
    if m.itself:
        for r in all_:
            r.value = None
        m.returns = None
        ended(m)
    m.idle = m.itself and all(isinstance(s, ast.Pass) or isinstance(s, ast.Expr) and isinstance(s.value, ast.Constant) for s in m.body)


def ended(m):
    if len(m.body) > 1 and isinstance(m.body[-1], ast.Return) and m.body[-1].value is None:
        m.body.pop()
    elif len(m.body) == 1 and isinstance(m.body[0], ast.Return):
        m.body = [like(ast.Pass(), m.body[0])]


class Withs(ast.NodeTransformer):
    def __init__(self, managers, ways, classes, f):
        self.managers, self.ways, self.classes = managers, ways, classes
        self.f = f
        self.named = {n.id for n in ast.walk(f) if isinstance(n, ast.Name)} | {a.arg for a in ast.walk(f) if isinstance(a, ast.arg)}

    def one(self, s):
        s = self.visit(s)
        return s if isinstance(s, list) else [s]

    def visit_FunctionDef(self, f):
        return self.generic_visit(f) if f is self.f else f

    def visit_With(self, s):
        self.generic_visit(s)
        body, rest = s.body, []
        for item in reversed(s.items):
            made = self.replaced(item, body, s)
            if made is None:
                rest.insert(0, item)
                body = [like(ast.With([item], body), s)]
            else:
                body = made
        return like(ast.With(s.items, s.body), s) if len(rest) == len(s.items) else body

    def replaced(self, item, body, s):
        e = item.context_expr
        name = e.func.id if isinstance(e, ast.Call) and isinstance(e.func, ast.Name) else None
        if name in self.managers:
            return self.object(item, self.managers[name], body, s)
        if name in self.ways:
            return self.inlined(item, self.ways[name], body, s)
        return None

    def object(self, item, c, body, s):
        enter = method(c, "__enter__", self.classes)
        target = item.optional_vars
        if enter.itself and isinstance(target, ast.Name):
            name = target.id
        else:
            name = fresh(c.name.rpartition(".")[2].lower(), self.named)

        def call(what):
            return ast.Call(ast.Attribute(ast.Name(name, ast.Load()), what, ast.Load()), [], [])
        out = [ast.Assign([ast.Name(name, ast.Store())], item.context_expr)]
        if target is not None and not enter.itself:
            out.append(ast.Assign([target], call("__enter__")))
        elif not enter.idle:
            out.append(ast.Expr(call("__enter__")))
        if enter.itself and target is not None and not isinstance(target, ast.Name):
            out.append(ast.Assign([target], ast.Name(name, ast.Load())))
        out.append(ast.Try(body, [], [], [ast.Expr(call("__exit__"))]))
        return [like(x, s) for x in out]

    def inlined(self, item, f, body, s):
        """The function's own statements around those of the `with`."""
        a, call = f.args, item.context_expr
        given = dict(zip([x.arg for x in a.args], call.args))
        given.update({k.arg: k.value for k in call.keywords})
        defaults = dict(zip([x.arg for x in a.args][len(a.args) - len(a.defaults):], a.defaults))
        wanted = [x.arg for x in a.args]
        if a.vararg or a.kwarg or a.kwonlyargs or a.posonlyargs or any(isinstance(x, ast.Starred) for x in call.args) \
                or not all(x in given or x in defaults for x in wanted):
            raise Refused(s, f"a with of {ast.unparse(call)}")
        steps = copy.deepcopy([x for x in f.body if not (isinstance(x, ast.Expr) and isinstance(x.value, ast.Constant))])
        stored = {n.id for x in steps for n in ast.walk(x) if isinstance(n, ast.Name) and isinstance(n.ctx, ast.Store)}
        new, out = {}, []
        for p in wanted:
            value = given.get(p, defaults.get(p))
            if p not in stored and isinstance(value, (ast.Constant, ast.Name)):
                new[p] = value
                continue
            new[p] = fresh(p, self.named)
            out.append(ast.Assign([ast.Name(new[p], ast.Store())], value))
        for n in sorted(stored - set(wanted)):
            new[n] = fresh(n, self.named)
        steps = [Put(new).visit(x) for x in steps]
        yields = [n for x in steps for n in ast.walk(x) if isinstance(n, (ast.Yield, ast.YieldFrom))]
        put = Body(item.optional_vars, body)
        steps = [y for x in steps for y in put.one(x)]
        if len(yields) != 1 or put.found is None:
            raise Refused(f, "a function with @contextmanager that does not yield once, for itself, in the middle or in a try")
        leaving = any(isinstance(n, ast.Return) for n in inside(body)) or any(isinstance(n, (ast.Break, ast.Continue)) for n in inside(body))
        if leaving and put.found != "always" and not (steps and steps[-1] is body[-1]):
            raise Refused(s, "a with that is left in the middle, of a function that then goes on")
        return [like(x, s) for x in (*out, *steps)]


class Put(ast.NodeTransformer):
    def __init__(self, new):
        self.new = new

    def visit_Name(self, n):
        x = self.new.get(n.id)
        if x is None:
            return n
        return ast.copy_location(ast.Name(x, n.ctx), n) if isinstance(x, str) else ast.copy_location(copy.deepcopy(x), n)


class Body:
    """Puts the body of the `with` where the function yields."""

    def __init__(self, target, body):
        self.target, self.body = target, body
        self.found = None

    def one(self, s, always=False):
        if isinstance(s, ast.Expr) and isinstance(s.value, ast.Yield):
            self.found = "always" if always else "before"
            first = []
            if self.target is not None:
                first = [like(ast.Assign([self.target], s.value.value or ast.Constant(None)), s)]
            return [*first, *self.body]
        if isinstance(s, ast.Try) and not s.handlers and not s.orelse:
            s.body = [y for x in s.body for y in self.one(x, True)]
        elif isinstance(s, ast.With):
            s.body = [y for x in s.body for y in self.one(x, always)]
        return [s]
