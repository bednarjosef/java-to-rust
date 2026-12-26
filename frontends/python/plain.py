"""Says with plainer statements of Python what the rest of the front end then need not know: generators,
memos, state that functions share with the function around them, assignments inside of conditions, `match`.
"""
import ast

from scopes import Refused, inside, own, parameters

CACHES = {"lru_cache", "cache", "functools.lru_cache", "functools.cache"}
# What changes the list, dict or set that it is called on.
CHANGING = {"append", "extend", "insert", "remove", "pop", "clear", "sort", "reverse", "add", "discard", "update",
            "appendleft", "popleft", "extendleft", "popitem", "setdefault", "push", "write", "writelines"}


def plainer(tree):
    """The program without what is only a shorter way to write something."""
    tree.body = Walruses().block(tree.body)
    for f in [n for n in ast.walk(tree) if isinstance(n, ast.FunctionDef)]:
        f.body = Walruses().block(f.body)
    Matches().visit(tree)
    named = {n.id for n in ast.walk(tree) if isinstance(n, ast.Name)} | \
            {n.name for n in ast.walk(tree) if isinstance(n, (ast.FunctionDef, ast.ClassDef))}
    memos(tree, tree.body, named, None)
    generators(tree, named)
    shared_state(tree, named)
    ast.fix_missing_locations(tree)
    return tree


def like(node, at):
    """`node` and what is in it, where `at` is."""
    for n in ast.walk(node):
        if not hasattr(n, "lineno") and isinstance(n, (ast.expr, ast.stmt, ast.arg, ast.keyword)):
            ast.copy_location(n, at)
    return node


def statements(text, at, **given):
    """The statements of a text, with other expressions for some of its names."""
    class Put(ast.NodeTransformer):
        def visit_Name(self, n):
            new = given.get(n.id)
            if new is None:
                return n
            return ast.Name(new, n.ctx) if isinstance(new, str) else new
    tree = ast.parse(text)
    for n in ast.walk(tree):
        for a in ("lineno", "col_offset", "end_lineno", "end_col_offset"):
            if hasattr(n, a):
                delattr(n, a)
    return [like(Put().visit(s), at) for s in tree.body]


def fresh(name, named):
    """A name like `name` that the program does not have yet."""
    out, n = name, 1
    while out in named:
        n += 1
        out = f"{name}{n}"
    named.add(out)
    return out


def camel(name):
    return "".join(w[:1].upper() + w[1:] for w in name.split("_"))


def bodies(node):
    """The lists of statements directly in a statement."""
    for name in ("body", "orelse", "finalbody"):
        if isinstance(getattr(node, name, None), list):
            yield name, getattr(node, name)
    for h in getattr(node, "handlers", []):
        yield from ((h, b) for _, b in bodies(h))


def each_block(body, change):
    """`change` on every list of statements of a function, those inside first."""
    for s in body:
        if isinstance(s, (ast.FunctionDef, ast.ClassDef)):
            continue
        for name in ("body", "orelse", "finalbody"):
            inner = getattr(s, name, None)
            if isinstance(inner, list) and inner:
                setattr(s, name, each_block(inner, change))
        for h in getattr(s, "handlers", []):
            h.body = each_block(h.body, change)
    return change(body)


# ---- assignments inside of conditions


class Walruses:
    """`if (m := f(x)):` is `m = f(x)` and then `if m:`, where the condition begins with it."""

    def block(self, body):
        out = []
        for s in body:
            if isinstance(s, (ast.FunctionDef, ast.ClassDef)):
                out.append(s)
                continue
            for name in ("body", "orelse", "finalbody"):
                inner = getattr(s, name, None)
                if isinstance(inner, list) and inner:
                    setattr(s, name, self.block(inner))
            for h in getattr(s, "handlers", []):
                h.body = self.block(h.body)
            for c in getattr(s, "cases", []):
                c.body = self.block(c.body)
            if isinstance(s, ast.While):
                before, s.test = self.first(s.test)
                if before:
                    leave = like(ast.If(ast.UnaryOp(ast.Not(), s.test), [ast.Break()], []), s)
                    if s.orelse:
                        raise Refused(s, "a loop with an else and an assignment in its condition")
                    s.test, s.body = like(ast.Constant(True), s), [*before, leave, *s.body]
                out.append(s)
                continue
            field = {ast.If: "test", ast.Expr: "value", ast.Assign: "value", ast.Return: "value", ast.For: "iter"}.get(type(s))
            if field and getattr(s, field) is not None:
                before, value = self.first(getattr(s, field))
                setattr(s, field, value)
                out += before
            out.append(s)
        return out

    def first(self, e):
        """The assignments that an expression begins with, and what is left of it."""
        if isinstance(e, ast.NamedExpr):
            before, value = self.first(e.value)
            set_ = like(ast.Assign([ast.Name(e.target.id, ast.Store())], value), e)
            return [*before, set_], like(ast.Name(e.target.id, ast.Load()), e)
        for field, at in (("left", None), ("operand", None), ("values", 0), ("func", None), ("value", None), ("args", 0)):
            inner = getattr(e, field, None)
            if isinstance(inner, list):
                inner = inner[at] if inner else None
            if field == "args" and not isinstance(getattr(e, "func", None), ast.Name):
                continue
            if isinstance(inner, ast.expr) and not isinstance(e, (ast.Lambda, ast.IfExp, ast.Constant)):
                before, value = self.first(inner)
                if before:
                    if at is None:
                        setattr(e, field, value)
                    else:
                        getattr(e, field)[at] = value
                return before, e
        return [], e


# ---- match


class Matches(ast.NodeTransformer):
    """`match` as the tests that it makes one after the other."""

    def __init__(self):
        self.n = 0

    def visit_Match(self, s):
        self.generic_visit(s)
        before, on = [], s.subject
        if not isinstance(on, (ast.Name, ast.Tuple)) or isinstance(on, ast.Tuple) and not all(
                isinstance(x, (ast.Name, ast.Constant)) for x in on.elts):
            self.n += 1
            name = f"subject{self.n if self.n > 1 else ''}"
            before = [like(ast.Assign([ast.Name(name, ast.Store())], on), s)]
            on = ast.Name(name, ast.Load())
        out = top = []
        for c in s.cases:
            tests, names = self.pattern(c.pattern, on)
            bound = [like(ast.Assign([ast.Name(n, ast.Store())], v), c.pattern) for n, v in names]
            guard = c.guard
            if guard is not None and names:
                given = dict(names)

                class Put(ast.NodeTransformer):
                    def visit_Name(self, n):
                        return given.get(n.id, n)
                guard = Put().visit(guard)
            tests += [guard] if guard is not None else []
            if not tests:
                out += bound + c.body
                break
            test = tests[0] if len(tests) == 1 else ast.BoolOp(ast.And(), tests)
            made = like(ast.If(test, bound + c.body, []), c.pattern)
            out.append(made)
            out = made.orelse
        return before + top

    def pattern(self, p, on):
        """The tests that a pattern makes, and the names that it gives."""
        if isinstance(p, ast.MatchValue):
            return [ast.Compare(on, [ast.Eq()], [p.value])], []
        if isinstance(p, ast.MatchSingleton):
            return [ast.Compare(on, [ast.Is()], [ast.Constant(p.value)])], []
        if isinstance(p, ast.MatchOr):
            parts = [self.pattern(x, on) for x in p.patterns]
            if any(names for _, names in parts):
                raise Refused(p, "a pattern with | that gives names")
            if any(not tests for tests, _ in parts):
                return [], []
            each = [tests[0] if len(tests) == 1 else ast.BoolOp(ast.And(), tests) for tests, _ in parts]
            return [ast.BoolOp(ast.Or(), each)], []
        if isinstance(p, ast.MatchAs):
            tests, names = self.pattern(p.pattern, on) if p.pattern else ([], [])
            return tests, names + ([(p.name, on)] if p.name else [])
        if isinstance(p, ast.MatchSequence):
            return self.sequence(p, on)
        if isinstance(p, ast.MatchClass):
            tests, names = [ast.Call(ast.Name("isinstance", ast.Load()), [on, p.cls], [])], []
            if p.patterns:
                places = [ast.Call(ast.Name("__part__", ast.Load()), [on, p.cls, ast.Constant(i)], []) for i in range(len(p.patterns))]
            else:
                places = []
            for x, part in [*zip(p.patterns, places),
                            *((x, ast.Attribute(on, a, ast.Load())) for a, x in zip(p.kwd_attrs, p.kwd_patterns))]:
                t, n = self.pattern(x, part)
                tests, names = tests + t, names + n
            return tests, names
        raise Refused(p, f"the pattern {ast.unparse(p)}")

    def sequence(self, p, on):
        def at(i):
            return ast.Subscript(on, ast.Constant(i) if i >= 0 else ast.UnaryOp(ast.USub(), ast.Constant(-i)), ast.Load())
        star = next((i for i, x in enumerate(p.patterns) if isinstance(x, ast.MatchStar)), None)
        n = len(p.patterns)
        if isinstance(on, ast.Tuple):
            if star is not None or n != len(on.elts):
                raise Refused(p, "a pattern of another length than what it is for")
            tests, places = [], on.elts
        else:
            length = ast.Call(ast.Name("len", ast.Load()), [on], [])
            tests = [ast.Compare(length, [ast.Eq() if star is None else ast.GtE()], [ast.Constant(n - (star is not None))])]
            places = [at(i) if star is None or i < star else at(i - n) for i in range(n)]
        names = []
        for i, (x, part) in enumerate(zip(p.patterns, places)):
            if i == star:
                if x.name:
                    end = ast.UnaryOp(ast.USub(), ast.Constant(n - 1 - i)) if i < n - 1 else None
                    names.append((x.name, ast.Subscript(on, ast.Slice(ast.Constant(i) if i else None, end), ast.Load())))
                continue
            t, more = self.pattern(x, part)
            tests, names = tests + t, names + more
        return tests, names


# ---- memos


def memos(tree, body, named, outer):
    """A function with `lru_cache` looks into a dict first, and puts there what it finds."""
    out = []
    for s in body:
        if isinstance(s, ast.FunctionDef):
            kept = [d for d in s.decorator_list if ast.unparse(d.func if isinstance(d, ast.Call) else d) not in CACHES]
            if len(kept) != len(s.decorator_list):
                s.decorator_list = kept
                if remembers(s):
                    name = fresh(f"{s.name}_memo", named)
                    out += statements(f"{name} = {{}}", s)
                    with_memo(s, name)
            s.body = memos(tree, s.body, named, s)
        out.append(s)
    return out if outer is not None else tree.body.__setitem__(slice(None), out)


def remembers(f):
    """Whether finding the function's value takes longer than looking it up."""
    return any(isinstance(n, (ast.Call, ast.For, ast.While, *(ast.ListComp, ast.GeneratorExp))) for n in inside(f.body))


def with_memo(f, name):
    ps = parameters(f)
    if not ps:
        raise Refused(f, "a cache of a function without parameters")
    key = ps[0] if len(ps) == 1 else f"({', '.join(ps)})"
    before = []
    if set(ps) & {n.id for n in inside(f.body) if isinstance(n, ast.Name) and isinstance(n.ctx, ast.Store)}:
        before = statements(f"memo_key = {key}", f)
        key = "memo_key"
    result = fresh("result", own(f))

    def store(body):
        out = []
        for s in body:
            if isinstance(s, ast.Return) and s.value is not None and id(s) not in cheap:
                if isinstance(s.value, ast.Name) and s.value.id not in ps:
                    out += statements(f"{name}[{key}] = {s.value.id}", s)
                    out.append(s)
                else:
                    out.append(like(ast.Assign([ast.Name(result, ast.Store())], s.value), s))
                    out += statements(f"{name}[{key}] = {result}", s)
                    out += ast.parse("def x(): return " + result).body[0].body
                    like(ast.copy_location(out[-1], s), s)
            else:
                out.append(s)
        return out

    # What is known at once is not worth a place in the memo.
    cheap = set()
    for s in f.body:
        if isinstance(s, ast.Expr) and isinstance(s.value, ast.Constant):
            continue
        if not isinstance(s, ast.If) or any(isinstance(n, (ast.For, ast.While)) for n in ast.walk(s)):
            break
        cheap |= {id(n) for n in ast.walk(s) if isinstance(n, ast.Return) and not any(
            isinstance(c, ast.Call) and not (isinstance(c.func, ast.Name) and c.func.id in ("len", "abs")) for c in ast.walk(n))}
    f.body = each_block(f.body, store)
    look = ast.parse(f"def x():\n if {key} in {name}: return {name}[{key}]").body[0].body[0]
    for n in ast.walk(look):
        if hasattr(n, "lineno"):
            ast.copy_location(n, f)
    f.body = [*before, look, *f.body]


# ---- generators


def yields(f):
    return [n for n in inside(f.body) if isinstance(n, (ast.Yield, ast.YieldFrom))]


def endless(f):
    """Whether a generator never stops by itself."""
    def loops(body):
        for s in body:
            if isinstance(s, ast.While) and isinstance(s.test, ast.Constant) and s.test.value:
                if not any(isinstance(n, (ast.Break, ast.Return)) for n in inside(s.body)):
                    return True
            for _, inner in bodies(s):
                if not isinstance(s, (ast.FunctionDef, ast.ClassDef)) and loops(inner):
                    return True
        return False
    return loops(f.body)


def generators(tree, named):
    """A generator makes the list of what it gives. One that never ends is an object with a method that gives
    the next value."""
    made = []
    for f in [n for n in ast.walk(tree) if isinstance(n, ast.FunctionDef)]:
        found = yields(f)
        if not found or any(ast.unparse(d).split(".")[-1] == "contextmanager" for d in f.decorator_list):
            continue
        f.effects = effects(f)
        if endless(f):
            made.append((f, stepping(f, named)))
            continue
        f.generator = True
        out = fresh("out", own(f))

        def push(body):
            new = []
            for s in body:
                if isinstance(s, ast.Expr) and isinstance(s.value, ast.Yield):
                    item = s.value.value or ast.Constant(None)
                    new.append(like(ast.Expr(ast.Call(ast.Attribute(ast.Name(out, ast.Load()), "append", ast.Load()), [item], [])), s))
                elif isinstance(s, ast.Expr) and isinstance(s.value, ast.YieldFrom):
                    new.append(like(ast.Expr(ast.Call(ast.Attribute(ast.Name(out, ast.Load()), "extend", ast.Load()), [s.value.value], [])), s))
                else:
                    for n in ast.walk(s) if not list(bodies(s)) and not isinstance(s, (ast.FunctionDef, ast.ClassDef)) else []:
                        if isinstance(n, (ast.Yield, ast.YieldFrom)):
                            raise Refused(n, "a yield whose value is used")
                    if isinstance(s, ast.Return):
                        s = like(ast.Return(ast.Name(out, ast.Load())), s)
                    new.append(s)
            return new

        f.body = each_block(f.body, push)
        first = statements(f"{out} = []", f)
        last = f.body[-1]
        f.body = [*first, *f.body]
        if not isinstance(last, ast.Return):
            f.body.append(like(ast.Return(ast.Name(out, ast.Load())), last))
        if f.returns is not None:
            f.returns = items_of(f.returns)
    if made:
        replaced = {id(f): c for f, c in made}
        for n in ast.walk(tree):
            if isinstance(getattr(n, "body", None), list):
                n.body = [replaced.get(id(s), s) for s in n.body]


def items_of(a):
    """`list[int]` for the annotation `Iterator[int]`."""
    if isinstance(a, ast.Subscript) and ast.unparse(a.value).rsplit(".", 1)[-1] in ("Iterator", "Iterable", "Generator"):
        item = a.slice.elts[0] if isinstance(a.slice, ast.Tuple) and ast.unparse(a.value).endswith("Generator") else a.slice
        return like(ast.Subscript(ast.Name("list", ast.Load()), item, ast.Load()), a)
    return None


def effects(f):
    """What running a generator does that someone could tell from when it happens: a set of words."""
    out = set()
    mine = own(f) - set(parameters(f))
    for n in inside(f.body):
        if isinstance(n, (ast.Raise, ast.Assert)):
            out.add("raises")
        if isinstance(n, ast.Call):
            name = n.func.id if isinstance(n.func, ast.Name) else n.func.attr if isinstance(n.func, ast.Attribute) else ""
            if name in ("print", "input", "open", "readline", "write"):
                out.add("prints")
            base = n.func.value if isinstance(n.func, ast.Attribute) else None
            if name in CHANGING and not (isinstance(base, ast.Name) and base.id in mine):
                out.add("changes")
        if isinstance(n, (ast.Attribute, ast.Subscript)) and isinstance(n.ctx, (ast.Store, ast.Del)):
            while isinstance(n, (ast.Attribute, ast.Subscript)):
                n = n.value
            if not (isinstance(n, ast.Name) and n.id in mine):
                out.add("changes")
        if isinstance(n, ast.Global):
            out.add("changes")
    return out


def stepping(f, named):
    """The class of the objects that give the values of an endless generator one after the other."""
    body = [s for s in f.body if not (isinstance(s, ast.Expr) and isinstance(s.value, ast.Constant))]
    loop = body[-1]
    found = yields(f)
    simple = isinstance(loop, ast.While) and isinstance(loop.test, ast.Constant) and len(found) == 1 \
        and isinstance(found[0], ast.Yield) and found[0].value is not None
    at = next((i for i, s in enumerate(loop.body) if isinstance(s, ast.Expr) and s.value is found[0]), None) if simple else None
    if at is None or f.decorator_list or any(isinstance(n, ast.Return) for n in inside(f.body)):
        return conditional(f, body, loop, found, named) or refuse_endless(f)
    before, after = loop.body[:at], loop.body[at + 1:]
    if any(isinstance(n, (ast.Continue, ast.Raise)) for n in inside(loop.body)) or effects(f) - {"changes"}:
        refuse_endless(f)
    name = fresh(camel(f.name), named)
    value = found[0].value
    changed = {n.id for n in inside(after) if isinstance(n, ast.Name) and isinstance(n.ctx, ast.Store)}
    read = {n.id for n in ast.walk(value) if isinstance(n, ast.Name)}
    if after and (changed & read or not isinstance(value, ast.Name)):
        given = fresh("value", own(f))
        steps = [*before, like(ast.Assign([ast.Name(given, ast.Store())], value), value), *after,
                 like(ast.Return(ast.Name(given, ast.Load())), value)]
    else:
        steps = [*before, *after, like(ast.Return(value), value)]
    return self_made(f, name, body[:-1], steps)


def conditional(f, body, loop, found, named):
    """`while True: if test: yield x; step` looks for the next one in a loop of its own."""
    if not (isinstance(loop, ast.While) and len(found) == 1 and isinstance(found[0], ast.Yield)) or f.decorator_list \
            or effects(f) - {"changes"} or any(isinstance(n, (ast.Return, ast.Continue)) for n in inside(f.body)):
        return None
    at = next((i for i, s in enumerate(loop.body) if isinstance(s, ast.If) and not s.orelse and any(
        isinstance(x, ast.Expr) and x.value is found[0] for x in s.body)), None)
    if at is None:
        return None
    test = loop.body[at]
    i = next(i for i, x in enumerate(test.body) if isinstance(x, ast.Expr) and x.value is found[0])
    given = fresh("value", own(f))
    after = loop.body[at + 1:]
    leave = [*test.body[:i], like(ast.Assign([ast.Name(given, ast.Store())], found[0].value), test),
             *test.body[i + 1:], *copies(after), like(ast.Return(ast.Name(given, ast.Load())), test)]
    test.body = leave
    return self_made(f, fresh(camel(f.name), named), body[:-1], [loop])


def copies(body):
    import copy
    return copy.deepcopy(body)


def refuse_endless(f):
    raise Refused(f, f"the generator {f.name}, which never ends and does more than give one value after the other")


def self_made(f, name, first, steps):
    """The class with the generator's variables as fields, a constructor and a method `__next__`."""
    # What only one step uses stays in it.
    kept = {n.id for s in first for n in ast.walk(s) if isinstance(n, ast.Name) and isinstance(n.ctx, ast.Store)}
    kept |= {p for p in parameters(f) if any(isinstance(n, ast.Name) and n.id == p for s in steps for n in ast.walk(s))}

    class Fields(ast.NodeTransformer):
        def visit_Name(self, n):
            return like(ast.Attribute(ast.Name("self", ast.Load()), n.id, n.ctx), n) if n.id in kept else n
    init = [like(ast.Assign([ast.Attribute(ast.Name("self", ast.Load()), p, ast.Store())], ast.Name(p, ast.Load())), f)
            for p in parameters(f) if p in kept]
    init += [Fields().visit(s) for s in first]
    args = f.args
    args.args = [ast.arg("self"), *args.args]
    this = ast.arguments([], [ast.arg("self")], None, [], [], None, [])
    out = ast.ClassDef(name, [], [], [], [])
    out.body = [
        ast.FunctionDef("__init__", args, init or [ast.Pass()], [], None, None, []),
        ast.FunctionDef("__next__", this, [Fields().visit(s) for s in steps], [], None, None, [])]
    out.endless = f.name
    like(out, f)
    for n in ast.walk(out):
        if isinstance(n, ast.arguments):
            for a in n.args:
                ast.copy_location(a, f)
    return out


# ---- what functions share with the one around them


def shared_state(tree, named):
    """The variables of a function that one inside of it gives new values become the fields of an object."""
    classes = []
    for f in [n for n in ast.walk(tree) if isinstance(n, ast.FunctionDef)]:
        inner = [n for n in inside(f.body) if isinstance(n, ast.FunctionDef)]
        shared = set()
        for g in inner:
            shared |= {x for n in ast.walk(g) if isinstance(n, ast.Nonlocal) for x in n.names} & own(f)
        if not shared:
            continue
        name = fresh(camel(f.name) + "State", named)
        state = fresh("state", {n.id for n in ast.walk(f) if isinstance(n, ast.Name)} | own(f))
        put = Shared(shared, state)
        given = [like(ast.Assign([ast.Attribute(ast.Name(state, ast.Load()), p, ast.Store())], ast.Name(p, ast.Load())), f)
                 for p in parameters(f) if p in shared]
        f.body = [*statements(f"{state} = {name}()", f), *given, *(put.visit(s) for s in f.body)]
        c = ast.ClassDef(name, [], [], [ast.Pass()], [])
        c.fields = sorted(shared)
        classes.append(like(c, f))
    tree.body[:0] = classes


class Shared(ast.NodeTransformer):
    def __init__(self, names, state):
        self.names, self.state = names, state

    def visit_Name(self, n):
        if n.id not in self.names:
            return n
        return like(ast.Attribute(ast.Name(self.state, ast.Load()), n.id, n.ctx), n)

    def visit_Nonlocal(self, n):
        rest = [x for x in n.names if x not in self.names]
        return ast.copy_location(ast.Nonlocal(rest) if rest else ast.Pass(), n)

    def visit_FunctionDef(self, f):
        hidden = self.names & own(f)
        if hidden:
            f = Shared(self.names - hidden, self.state).visit(f) if self.names - hidden else f
            return f
        return self.generic_visit(f)
