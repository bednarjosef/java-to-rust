"""Programs of several files, and the parts of Python's library that are written in Python here.

All files become one tree. What a module declares gets the module's name in front of its own,
`shapes.area`, which no program can write as one name; what uses it gets that name, too. The
statements of a module stand where it is imported first, as they run then.
"""
import ast
import pathlib

from managed import managed
from plain import plainer
from settled import settled
from scopes import Refused, names, targets

LIBRARY = pathlib.Path(__file__).resolve().parent / "library"


class Module:
    def __init__(self, name, file, tree):
        self.name, self.file, self.tree = name, file, tree
        # What its names stand for: `area` is `shapes.area`, and `sh` the module `shapes`.
        self.names, self.modules = {}, {}
        self.linked = self.partial = False
        for n in ast.walk(tree):
            n.source = file


def linked(file, text):
    """The whole program that starts with the file."""
    return Linker(file).program(text)


def parsed(file, text):
    try:
        return plainer(ast.parse(text))
    except SyntaxError as e:
        raise Refused(ast.Pass(lineno=e.lineno or 0, source=file), f"not Python: {e.msg}") from e
    except Refused as e:
        e.file = e.file or file
        raise


def declared(tree):
    """The names that the statements of a module give something."""
    out = []
    for s in tree.body:
        if isinstance(s, (ast.FunctionDef, ast.ClassDef)):
            out.append(s.name)
        elif isinstance(s, (ast.Import, ast.ImportFrom)):
            out += [a.asname or a.name.split(".")[0] for a in s.names]
        else:
            out += [n.id for n in names(s) if isinstance(n.ctx, ast.Store)]
    return out


def starts(s):
    """Whether it is what a file does only if it is the program."""
    return isinstance(s, ast.If) and ast.unparse(s.test) == "__name__ == '__main__'"


class Linker:
    def __init__(self, file):
        self.file = file
        self.found = {}

    def program(self, text):
        main = Module("", self.file, parsed(self.file, text))
        main.tree.body = [*self.texts(main.tree), *self.body(main)]
        return settled(managed(main.tree))

    def texts(self, tree):
        """The methods of texts that are written in Python, if the program has one of them."""
        asked = {n.func.attr for n in ast.walk(tree) if isinstance(n, ast.Call) and isinstance(n.func, ast.Attribute)}
        file = LIBRARY / "texts.py"
        made = parsed(file, file.read_text())
        made.body = [f for f in made.body if isinstance(f, ast.FunctionDef) and f.name in asked]
        if not made.body:
            return []
        m = Module("texts", file, made)
        m.names = {f.name: f"texts.{f.name}" for f in made.body}
        return self.body(m)

    # ---- where modules are

    def module(self, name, node):
        """The module of this name, if it is a file of the program or of our library."""
        if name not in self.found:
            path = name.replace(".", "/")
            places = [self.file.parent / f"{path}.py", self.file.parent / path / "__init__.py", LIBRARY / f"{path}.py"]
            file = next((p for p in places if p.is_file() and p.resolve() != self.file.resolve()), None)
            m = self.found[name] = file and Module(name, file, parsed(file, file.read_text()))
            if m:
                m.package = name if file.name == "__init__.py" else name.rpartition(".")[0]
                m.names = {n: f"{name}.{n}" for n in declared(m.tree)}
                # What we have not written of a module of Python's stays a name of its library.
                m.partial = file.parent == LIBRARY
                m.tree.body = [s for s in m.tree.body if not starts(s)]
        return self.found[name]

    def imported(self, m, s):
        """The modules of the program that the statement imports, and what is left of it."""
        found, rest = [], []
        for a in s.names:
            if isinstance(s, ast.Import):
                one = self.module(a.name, s)
                if one is None:
                    rest.append(a)
                    continue
                if a.asname:
                    m.modules[a.asname] = one
                else:
                    m.modules[a.name] = one
                if one.partial:
                    rest.append(a)
                else:
                    m.names.pop(a.asname or a.name.split(".")[0], None)
                found.append(one)
                continue
            package = getattr(m, "package", "")
            for _ in range(s.level - 1):
                package = package.rpartition(".")[0]
            of = ".".join(p for p in ((package if s.level else ""), s.module) if p)
            one = self.module(of, s) if of else None
            # A directory is a package also without a file of its own.
            whole = one or s.level or of and (self.file.parent / of.replace(".", "/")).is_dir()
            inner = self.module(f"{of}.{a.name}" if of else a.name, s) if a.name != "*" and whole else None
            if inner and not (one and a.name in one.names):
                m.modules[a.asname or a.name] = inner
                m.names.pop(a.asname or a.name, None)
                found.append(inner)
            elif one is None or one.partial and a.name not in one.names:
                rest.append(a)
            else:
                found.append(one)
                if a.name == "*":
                    m.names.update({n: x for n, x in one.names.items() if not n.startswith("_")})
                elif a.name not in one.names:
                    raise Refused(s, f"{a.name}, which {of} does not have")
                else:
                    m.names[a.asname or a.name] = one.names[a.name]
        return found, rest

    # ---- putting them together

    def link(self, m):
        """The statements of the module, where it is imported first."""
        if m.linked:
            return []
        m.linked = True
        return self.body(m)

    def body(self, m):
        """The statements of the module with those of the modules that it imports, and with whole names."""
        new = []
        kept = {}
        for n in [n for n in ast.walk(m.tree) if isinstance(n, (ast.Import, ast.ImportFrom))]:
            found, rest = self.imported(m, n)
            kept[id(n)] = rest
            for x in found:
                new += self.link(x)
        tree = Names(m, kept).visit(m.tree)
        first = [s for s in tree.body if isinstance(s, ast.ImportFrom) and s.module == "__future__"]
        rest = [s for s in tree.body if s not in first]
        for s in rest:
            s.module_name = m.name
        return [*new, *rest] if m.name else [*first, *new, *rest]


class Names(ast.NodeTransformer):
    """Gives what a module uses the names that the whole program has for it."""

    def __init__(self, m, kept):
        self.m, self.kept = m, kept
        self.free = set()
        for s in m.tree.body:
            self.look(s)

    def look(self, s):
        """Finds the names in it that are the module's own, not those of a function."""
        if isinstance(s, ast.ClassDef):
            for x in (*s.bases, *s.decorator_list, *(k.value for k in s.keywords)):
                self.look(x)
            for x in s.body:
                self.look(x)
            return
        self.free |= {id(n) for n in names(s)}
        for f in ast.walk(s):
            if isinstance(f, ast.FunctionDef):
                for x in (*f.decorator_list, f.returns, *(a.annotation for a in ast.walk(f.args) if isinstance(a, ast.arg))):
                    if x is not None:
                        self.free |= {id(n) for n in names(x)}

    def whole(self, name):
        return self.m.names.get(name, name)

    def said(self, a):
        """An annotation that is written as a text."""
        if isinstance(a, ast.Constant) and isinstance(a.value, str) and self.m.names:
            e = ast.parse(a.value, mode="eval").body
            for n in ast.walk(e):
                ast.copy_location(n, a)
                n.source = self.m.file
            self.free |= {id(n) for n in names(e)}
            return e
        return a

    def visit_Name(self, n):
        if id(n) in self.free and n.id in self.m.names:
            n.id = self.whole(n.id)
        return n

    def visit_Attribute(self, n):
        path = ast.unparse(n.value) if isinstance(n.value, (ast.Name, ast.Attribute)) else None
        first = n.value
        while isinstance(first, ast.Attribute):
            first = first.value
        if path in self.m.modules and id(first) in self.free:
            of = self.m.modules[path]
            if n.attr not in of.names:
                if of.partial:
                    return self.generic_visit(n)
                raise Refused(n, f"{path}.{n.attr}")
            out = ast.copy_location(ast.Name(of.names[n.attr], n.ctx), n)
            out.source = self.m.file
            return out
        return self.generic_visit(n)

    def visit_Global(self, n):
        n.names = [self.whole(x) for x in n.names]
        return n

    def visit_arg(self, n):
        n.annotation = self.said(n.annotation)
        return self.generic_visit(n)

    def visit_AnnAssign(self, n):
        n.annotation = self.said(n.annotation)
        return self.generic_visit(n)

    def visit_FunctionDef(self, n):
        n.returns = self.said(n.returns)
        if n in self.m.tree.body:
            n.name = self.whole(n.name)
        return self.generic_visit(n)

    def visit_ClassDef(self, n):
        if n in self.m.tree.body:
            n.name = self.whole(n.name)
        if hasattr(n, "endless"):
            n.endless = self.whole(n.endless)
        return self.generic_visit(n)

    def visit_Import(self, n):
        n.names = self.kept.get(id(n), n.names)
        for a in n.names:
            own = a.asname or a.name.split(".")[0]
            if self.whole(own) != own:
                a.name, a.asname = a.name if a.asname else own, self.whole(own)
        return n if n.names else ast.copy_location(ast.Pass(source=self.m.file), n)

    def visit_ImportFrom(self, n):
        n.names = self.kept.get(id(n), n.names)
        for a in n.names:
            a.asname = self.whole(a.asname or a.name)
        return n if n.names else ast.copy_location(ast.Pass(source=self.m.file), n)
