"""Where the locals of a Python function begin.

A Python local belongs to its whole function; one of Core belongs to the block that declares it.
From which assignments can still be read where (`live`), this decides for every local whether it is
declared where it first gets a value or before a statement that gives it one inside. A name that
serves several times for things that have nothing to do with each other becomes several locals:
`i`, `i#2`.
"""
import ast


class Refused(Exception):
    """The program uses something that this front end does not translate."""

    def __init__(self, node, message):
        super().__init__(message)
        self.line = getattr(node, "lineno", 0)
        self.file = getattr(node, "source", None)


COMPREHENSIONS = (ast.ListComp, ast.SetComp, ast.DictComp, ast.GeneratorExp)


def targets(node):
    """The names that an assignment to `node` gives a value."""
    if isinstance(node, ast.Name):
        return [node.id]
    if isinstance(node, (ast.Tuple, ast.List)):
        return [n for e in node.elts for n in targets(e)]
    if isinstance(node, ast.Starred):
        return targets(node.value)
    return []


def reads(node, hidden=frozenset()):
    """The names that an expression, or the target of an assignment, reads."""
    if node is None:
        return set()
    if isinstance(node, ast.Name):
        return {node.id} - hidden if isinstance(node.ctx, ast.Load) else set()
    if isinstance(node, ast.Lambda):
        defaults = set().union(*(reads(d, hidden) for d in node.args.defaults))
        return defaults | reads(node.body, hidden | {a.arg for a in node.args.args})
    if isinstance(node, ast.FunctionDef):
        return {n.id for n in names(node, hidden) if isinstance(n.ctx, ast.Load)}
    if isinstance(node, COMPREHENSIONS):
        out = set()
        for g in node.generators:
            out |= reads(g.iter, hidden)
            hidden = hidden | set(targets(g.target))
            for c in g.ifs:
                out |= reads(c, hidden)
        parts = [node.key, node.value] if isinstance(node, ast.DictComp) else [node.elt]
        return out.union(*(reads(p, hidden) for p in parts))
    return set().union(*(reads(c, hidden) for c in ast.iter_child_nodes(node)))


def names(node, hidden=frozenset()):
    """The nodes that name something of the function, without what comprehensions bind. Those in a
    function inside of it are the ones that it has from outside."""
    if isinstance(node, ast.Name):
        if node.id not in hidden:
            yield node
        return
    if isinstance(node, ast.ClassDef):
        return
    if isinstance(node, ast.FunctionDef):
        for d in node.args.defaults:
            yield from names(d, hidden)
        inner = hidden | own(node)
        for s in node.body:
            yield from names(s, inner)
        return
    if isinstance(node, ast.Lambda):
        for d in node.args.defaults:
            yield from names(d, hidden)
        yield from names(node.body, hidden | {a.arg for a in node.args.args})
        return
    if isinstance(node, COMPREHENSIONS):
        for g in node.generators:
            yield from names(g.iter, hidden)
            hidden = hidden | set(targets(g.target))
            for c in g.ifs:
                yield from names(c, hidden)
        for p in [node.key, node.value] if isinstance(node, ast.DictComp) else [node.elt]:
            yield from names(p, hidden)
        return
    if isinstance(node, ast.ExceptHandler) and node.name:
        hidden = hidden - {node.name}
    for c in ast.iter_child_nodes(node):
        yield from names(c, hidden)


def parameters(node):
    a = node.args
    return [p.arg for p in (*a.posonlyargs, *a.args, *([a.vararg] if a.vararg else []), *a.kwonlyargs,
                            *([a.kwarg] if a.kwarg else []))]


def inside(body):
    """The statements and expressions of a function, without those of functions inside of it."""
    todo = list(body)
    while todo:
        n = todo.pop()
        yield n
        if not isinstance(n, (ast.FunctionDef, ast.ClassDef, ast.Lambda)):
            todo += ast.iter_child_nodes(n)


def own(node):
    """The names that belong to a function: its parameters, and what it gives a value itself."""
    out, others = set(parameters(node)), set()
    for n in inside(node.body):
        if isinstance(n, ast.Name) and isinstance(n.ctx, ast.Store):
            out.add(n.id)
        elif isinstance(n, ast.ExceptHandler) and n.name:
            out.add(n.name)
        elif isinstance(n, ast.FunctionDef):
            out.add(n.name)
        elif isinstance(n, (ast.Global, ast.Nonlocal)):
            others.update(n.names)
    return out - others


def handed(n):
    """The functions that are written into a call of Python's own that calls them at once."""
    if isinstance(n, ast.Call):
        name = n.func.id if isinstance(n.func, ast.Name) else n.func.attr if isinstance(n.func, ast.Attribute) else ""
        if name in ("sorted", "sort", "min", "max", "map", "filter", "reduce"):
            for a in (*n.args, *(k.value for k in n.keywords)):
                if isinstance(a, ast.Lambda) or isinstance(a, ast.Name):
                    yield a


def kept(body):
    """The functions that are written out in the statements and that can be called later."""
    at_once = {id(a) for s in body for n in ast.walk(s) for a in handed(n)}
    for s in body:
        for n in ast.walk(s):
            if isinstance(n, (ast.Lambda, ast.FunctionDef)) and id(n) not in at_once:
                yield n


def blocks(s):
    """The blocks inside a statement."""
    if isinstance(s, (ast.If, ast.While, ast.For)):
        return [b for b in (s.body, s.orelse) if b]
    if isinstance(s, ast.With):
        return [s.body]
    if isinstance(s, ast.Try):
        return [b for b in (s.body, *(h.body for h in s.handlers), s.orelse, s.finalbody) if b]
    return []


class Scopes:
    """The locals of one function: `outer` are names that belong to someone else. What a function has that
    is written inside of this one and called later is one variable from the first use to the last."""

    def __init__(self, body, params, outer):
        self.out = {}
        self.entry = {}
        self.lets = {}
        self.before = {}
        self.loops = {}
        self.count = {}
        self.caught = set()
        self.bound = {n for s in body for n in self._bound(s)}
        self.local = (self.bound | set(params)) - set(outer)
        self.kept = {id(f) for f in kept(body)}
        self.captured = {n.id for f in kept(body) for n in names(f)} & self.local
        self.block(body, frozenset(), frozenset(), frozenset())
        for p in params:
            self.count[p] = 1
        self.place(body, self.bound - set(params) - set(outer))

    @staticmethod
    def _bound(s):
        return [n.id for n in names(s) if isinstance(n.ctx, ast.Store)]

    # ---- what can still be read

    def block(self, body, out, brk, cont, raised=frozenset()):
        for s in reversed(body):
            out = out | raised
            self.out[id(s)] = self.out.get(id(s), frozenset()) | out
            out = self.statement(s, out, brk, cont, raised) & self.local
        if body:
            self.entry[id(body[0])] = self.entry.get(id(body[0]), frozenset()) | out
        return out

    def statement(self, s, out, brk, cont, raised):
        if isinstance(s, ast.Assign):
            for t in s.targets:
                out = (out - set(targets(t))) | reads(t)
            return out | reads(s.value)
        if isinstance(s, ast.AnnAssign):
            if s.value is None:
                return out
            return (out - set(targets(s.target))) | reads(s.target) | reads(s.value)
        if isinstance(s, ast.AugAssign):
            return out | set(targets(s.target)) | reads(s.target) | reads(s.value)
        if isinstance(s, ast.If):
            return (reads(s.test) | self.block(s.body, out, brk, cont, raised)
                    | self.block(s.orelse, out, brk, cont, raised))
        if isinstance(s, (ast.While, ast.For)):
            test = reads(s.test) if isinstance(s, ast.While) else set()
            bound = set(targets(s.target)) | set() if isinstance(s, ast.For) else set()
            after = self.block(s.orelse, out, brk, cont, raised)
            head = frozenset(test | after)
            while True:
                more = head | (self.block(s.body, head, out, head, raised) - bound)
                if more == head:
                    break
                head = more
            if isinstance(s, ast.For):
                return head | reads(s.iter) | reads(s.target)
            return head
        if isinstance(s, ast.Try):
            last = self.block(s.finalbody, out, brk, cont, raised) if s.finalbody else out
            always = last if s.finalbody else frozenset()
            handled = frozenset(always)
            for h in s.handlers:
                inner = self.block(h.body, last, brk | always, cont | always, raised | always)
                handled = handled | (inner - {h.name})
            other = self.block(s.orelse, last, brk | always, cont | always, raised | always)
            inside = self.block(s.body, other, brk | always, cont | always, raised | handled)
            return inside | handled
        if isinstance(s, ast.Return):
            return reads(s.value) | raised
        if isinstance(s, ast.Raise):
            return reads(s.exc) | raised
        if isinstance(s, ast.Break):
            return brk
        if isinstance(s, ast.Continue):
            return cont
        if isinstance(s, ast.With):
            inner = self.block(s.body, out, brk, cont, raised)
            for i in reversed(s.items):
                inner = (inner - set(targets(i.optional_vars))) | reads(i.context_expr)
            return inner
        if isinstance(s, ast.ClassDef):
            return out
        return out.union(*(reads(c) for c in ast.iter_child_nodes(s)))

    # ---- where each begins

    def place(self, body, pending):
        for x in sorted(pending):
            here = [s for s in body if any(n.id == x for n in names(s))]
            while here:
                n = len(here) if x in self.captured else 1
                while n < len(here) and x in self.out[id(here[n - 1])]:
                    n += 1
                part, here = here[:n], here[n:]
                self.begin(x, part, body)

    def begin(self, x, part, body):
        first = part[0]
        inside = blocks(first)
        if len(part) == 1 and inside and x not in self.out[id(first)]:
            loop = isinstance(first, ast.For) and x in targets(first.target)
            if loop:
                web = self.web(x)
                self.loops.setdefault(id(first), set()).add(x)
                self.name(x, web, [first])
                return
            own = [b for b in inside if any(n.id == x for s in b for n in names(s))]
            tests = [n for n in names(first) if n.id == x]
            within = [n for b in own for s in b for n in names(s) if n.id == x]
            if len(tests) == len(within) and all(x not in self.entry.get(id(b[0]), ()) for b in own):
                for b in own:
                    self.place(b, {x})
                return
        web = self.web(x)
        value = getattr(first, "value", None)
        straight = isinstance(first, ast.Assign) and any(x in targets(t) for t in first.targets)
        if (straight or isinstance(first, ast.AnnAssign) and value and x in targets(first.target)) and x not in reads(value):
            self.lets.setdefault(id(first), set()).add(x)
        else:
            self.before.setdefault(id(first), []).append((x, web))
        self.name(x, web, part)

    def web(self, x):
        n = self.count.get(x, 0) + 1
        self.count[x] = n
        return x if n == 1 else f"{x}#{n}"

    def name(self, x, web, part):
        for s in part:
            for n in names(s):
                if n.id == x:
                    n.web = web
