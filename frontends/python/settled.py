"""Parameters that get the same thing in every call, which is known from outside of the function: `None`, or what the
program was called with. The function then has that thing instead: `main(argv=None)`.
"""
import ast
import copy

OUTSIDE = ("None", "sys.argv", "sys.argv[1:]")


def settled(tree):
    """The program without such parameters."""
    while any([settle(tree, f) for f in tree.body if isinstance(f, ast.FunctionDef)]):
        pass
    return tree


def settle(tree, f):
    a = f.args
    if f.decorator_list or a.vararg or a.kwarg or a.posonlyargs or not (a.args or a.kwonlyargs):
        return False
    calls = [n for n in ast.walk(tree) if isinstance(n, ast.Call) and isinstance(n.func, ast.Name) and n.func.id == f.name]
    uses = [n for n in ast.walk(tree) if isinstance(n, ast.Name) and n.id == f.name]
    if not calls or len(uses) != len(calls) or any(
            isinstance(x, ast.Starred) or isinstance(x, ast.keyword) and x.arg is None for c in calls for x in (*c.args, *c.keywords)):
        return False
    done = False
    for p in [*a.args, *a.kwonlyargs]:
        given = [value_of(c, a, p) for c in calls]
        texts = {ast.unparse(v) if v is not None else "" for v in given}
        if len(texts) != 1 or not texts <= set(OUTSIDE) or not put(f, p.arg, given[0]):
            continue
        for c in calls:
            leave_out(c, a, p)
        remove(a, p)
        done = True
    return done


def value_of(call, a, p):
    """What the call gives the parameter."""
    for k in call.keywords:
        if k.arg == p.arg:
            return k.value
    if p in a.args:
        i = a.args.index(p)
        if i < len(call.args):
            return call.args[i]
        i -= len(a.args) - len(a.defaults)
        return a.defaults[i] if i >= 0 else None
    return a.kw_defaults[a.kwonlyargs.index(p)]


def leave_out(call, a, p):
    call.keywords = [k for k in call.keywords if k.arg != p.arg]
    if p in a.args and a.args.index(p) < len(call.args):
        del call.args[a.args.index(p)]


def remove(a, p):
    if p in a.kwonlyargs:
        i = a.kwonlyargs.index(p)
        del a.kwonlyargs[i], a.kw_defaults[i]
        return
    i = a.args.index(p)
    at = i - (len(a.args) - len(a.defaults))
    del a.args[i]
    if at >= 0:
        del a.defaults[at]


def put(f, name, value):
    """Whether the function can do without the parameter; then the value stands for it."""
    stored = [n for n in ast.walk(f) if isinstance(n, ast.Name) and n.id == name and not isinstance(n.ctx, ast.Load)]
    within = [n for n in ast.walk(f) if n is not f and isinstance(n, (ast.FunctionDef, ast.Lambda)) and name in {
        x.arg for x in (*n.args.args, *n.args.kwonlyargs)}]
    if within or any(isinstance(n, (ast.Global, ast.Nonlocal)) and name in n.names for n in ast.walk(f)):
        return False
    if stored:
        # `if argv is None: argv = sys.argv[1:]`, before anybody asks for it.
        start = 1 if f.body and isinstance(f.body[0], ast.Expr) and isinstance(f.body[0].value, ast.Constant) else 0
        s = f.body[start] if start < len(f.body) else None
        if ast.unparse(value) != "None" or len(stored) != 1:
            return False
        if isinstance(s, ast.If) and ast.unparse(s.test) == f"{name} is None" and not s.orelse and len(s.body) == 1:
            s = s.body[0]
        elif not (isinstance(s, ast.Assign) and any(isinstance(n, ast.Name) and n.id == name for n in ast.walk(s.value))):
            return False
        if not isinstance(s, ast.Assign) or s.targets != stored:
            return False
        s.value = Known(name, value).visit(s.value)
        f.body[start] = s
        return True
    f.body = [Known(name, value).visit(s) for s in f.body]
    f.body = [x for s in f.body for x in (s if isinstance(s, list) else [s])] or [ast.copy_location(ast.Pass(), f)]
    return True


class Known(ast.NodeTransformer):
    """Puts the value for the name, and drops the ways that a program with it cannot take."""

    def __init__(self, name, value):
        self.name, self.value = name, value

    def visit_Name(self, n):
        return ast.copy_location(copy.deepcopy(self.value), n) if n.id == self.name else n

    def truth(self, e):
        """Whether the condition holds, if that is known."""
        if isinstance(e, ast.Constant) and e.value is None:
            return False
        if isinstance(e, ast.Compare) and len(e.ops) == 1 and isinstance(e.ops[0], (ast.Is, ast.IsNot)) \
                and all(ast.unparse(x) in OUTSIDE for x in (e.left, e.comparators[0])) and ast.unparse(e.comparators[0]) == "None":
            return (ast.unparse(e.left) == "None") == isinstance(e.ops[0], ast.Is)
        if isinstance(e, ast.UnaryOp) and isinstance(e.op, ast.Not) and self.truth(e.operand) is not None:
            return not self.truth(e.operand)
        return None

    def visit_IfExp(self, n):
        self.generic_visit(n)
        truth = self.truth(n.test)
        return n if truth is None else n.body if truth else n.orelse

    def visit_BoolOp(self, n):
        self.generic_visit(n)
        while len(n.values) > 1 and self.truth(n.values[0]) is not None:
            if self.truth(n.values[0]) == isinstance(n.op, ast.Or):
                return n.values[0]
            del n.values[0]
        return n if len(n.values) > 1 else n.values[0]

    def visit_If(self, n):
        self.generic_visit(n)
        truth = self.truth(n.test)
        return n if truth is None else n.body if truth else n.orelse or ast.copy_location(ast.Pass(), n)
