"""The types of a Python program, as the front end finds them.

A type is a node that is shared by everything that must have it, and that is filled in while the
program is read; it is read again until nothing about any type changes.

A node also says a little about the values. Of a `str`: whether a single character can be in its
place (`single`), and whether anything longer or shorter can (`long`); where nothing longer can, it
becomes Core's character. Of a dict: which `defaultdict` made it (`default`), and whether a plain
one did (`plain`).
"""
from scopes import Refused


class T:
    __slots__ = ("con", "args", "up", "single", "long", "key", "default", "plain")

    def __init__(self, con=None, args=(), key=None):
        self.con = con
        self.args = list(args)
        self.up = None
        self.single = False
        self.long = False
        self.key = key
        self.default = None
        self.plain = False

    def __repr__(self):
        return show(self)


INT, FLOAT, BOOL, NONE, NEVER = T("int"), T("float"), T("bool"), T("none"), T("never")
PRIMS = {"int": "I64", "float": "F64", "bool": "Bool"}


class Again(Exception):
    """A type turned out to be optional, or a float, where that was not known: the program is read
    once more."""


class Types:
    def __init__(self):
        self.changes = 0
        self.memo = {}
        # The places that can hold `None`, by the keys of their types.
        self.optional = set()
        # The places that get an int first and a float later: they hold floats.
        self.floats = set()

    def start(self):
        self.memo.clear()

    def new(self, key, con=None, args=()):
        """The type of what `key` names, the same one each time the program is read."""
        if key not in self.memo:
            t = T(con, args, key)
            if con is None and key in self.optional:
                t = T("opt", [T(key=(key, "some"))], key)
            elif con is None and key in self.floats:
                t = T("float", key=key)
            self.memo[key] = t
        return self.memo[key]

    def find(self, t):
        while t.up is not None:
            t = t.up
        return t

    def con(self, t):
        return self.find(t).con

    def arg(self, t, i=0):
        return self.find(self.find(t).args[i])

    def is_char(self, t):
        t = self.find(t)
        return t.con == "str" and t.single and not t.long

    def flags(self, a, b):
        """What can be in the text `a` can be in `b`."""
        a, b = self.find(a), self.find(b)
        for f in ("single", "long", "plain"):
            if getattr(a, f) and not getattr(b, f):
                setattr(b, f, True)
                self.changes += 1

    def unify(self, a, b, node):
        first, second = a, b
        a, b = self.find(a), self.find(b)
        if a is b:
            return
        if a.con is None or b.con is None:
            if a.con is not None:
                a, b = b, a
            if self.inside(a, b):
                raise Refused(node, "a container that holds itself")
            if b is FLOAT:
                b = self.new(("float of", id(a)), "float")
            a.up = b
            self.changes += 1
            return
        if a.con != b.con or len(a.args) != len(b.args):
            for x, y in ((first, b), (second, a)):
                if y.con in ("none", "opt") and x.key is not None and self.find(x).con not in ("none", "opt"):
                    self.optional.add(x.key)
                    raise Again()
                self.widen(x, y)
            raise Refused(node, f"{show(a)} and {show(b)} in the same place")
        self.flags(a, b)
        self.flags(b, a)
        for x, y in ((a, b), (b, a)):
            if x.default is not None and y.default is None:
                y.default = x.default
                self.changes += 1
        for x, y in zip(list(a.args), list(b.args)):
            self.unify(x, y, node)
        if a.con not in ("int", "bool", "none", "never") and FLOAT not in (a, b):
            a.up = b

    def widen(self, x, to):
        """Has the place `x` hold floats if it held ints, and `to` is a float."""
        if self.con(x) == "int" and self.con(to) == "float" and x.key is not None:
            self.floats.add(x.key)
            raise Again()

    def inside(self, a, b):
        b = self.find(b)
        return b is a or any(self.inside(a, x) for x in b.args)


def show(t):
    while t.up is not None:
        t = t.up
    if t.con is None:
        return "something of unknown type"
    if t.con.startswith("class:"):
        return t.con[6:]
    args = ", ".join(show(a) for a in t.args)
    return f"{t.con}[{args}]" if args else t.con
