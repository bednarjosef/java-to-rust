"""The types of a Python program, as the front end finds them.

A type is a node that is shared by everything that must have it, and that is filled in while the
program is read; it is read again until nothing about any type changes.

A node also says a little about the values. Of a `str`: whether a single character can be in its
place (`single`), and whether anything longer or shorter can (`long`); where nothing longer can, it
becomes Core's character. Of a dict: which `defaultdict` made it (`default`), and whether a plain
one did (`plain`). Of a list: whether it can be a tuple (`round`), whose length then is not part of
the type, and whether it can be a list (`square`), which only their texts tell apart.
"""
from scopes import Refused


class Mismatch(Refused):
    """Two types that are not the same where one place has both."""


class T:
    __slots__ = ("con", "args", "up", "single", "long", "key", "default", "plain", "round", "square")

    def __init__(self, con=None, args=(), key=None):
        self.con = con
        self.args = list(args)
        self.up = None
        self.single = False
        self.long = False
        self.key = key
        self.default = None
        self.plain = False
        self.round = False
        self.square = con == "list"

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
        # The places that get tuples of several lengths, or a list and a tuple: they hold lists.
        self.lists = set()
        # The functions that are called with several types: each call reads them anew.
        self.split = set()

    def start(self):
        self.memo.clear()

    @property
    def found(self):
        """How much is known from the times that the program was read before."""
        return len(self.optional) + len(self.floats) + len(self.lists) + len(self.split)

    def new(self, key, con=None, args=()):
        """The type of what `key` names, the same one each time the program is read."""
        if key not in self.memo:
            t = T(con, args, key)
            if con is None and key in self.optional:
                t = T("opt", [T(key=(key, "some"))], key)
            elif con is None and key in self.floats:
                t = T("float", key=key)
            elif con is None and key in self.lists:
                t = self.any_list(T("list", [T(key=(key, "item"))], key))
            self.memo[key] = t
        return self.memo[key]

    @staticmethod
    def round(t):
        """The list type `t` as that of a tuple."""
        t.round, t.square = True, False
        return t

    @staticmethod
    def any_list(t):
        t.round = t.square = False
        return t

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
        for f in ("single", "long", "plain", "round", "square"):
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
            raise Mismatch(node, f"{show(a)} and {show(b)} in the same place")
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
        if self.con(x) == "tuple" and x.key is not None and x.key not in self.lists and (
                self.con(to) == "list" or self.con(to) == "tuple" and len(self.find(to).args) != len(self.find(x).args)):
            self.lists.add(x.key)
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
