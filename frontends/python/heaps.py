"""Lists that a program only ever uses as heaps.

`heapq` keeps the order of a heap in an ordinary list. Where nothing but its functions sees the list,
and the least element, nobody can tell how the others lie in it: it is a queue that gives the least
element first, which languages have a type for.
"""
from shapes import T

# What asks nothing about the order of the list that it is given.
MILD = {"list.heap_push", "list.heap_pop", "list.heap_make", "len", "is_empty", "clear"}
QUEUES = {"list.heap_push": "deque.push_back", "list.heap_pop": "deque.pop_front", "list.at": "deque.first"}
# What has an order of its own in which no two different values are the same.
ORDERED = {"int", "str", "bool"}


class Heaps:
    def __init__(self, types):
        self.types = types
        self.heaps, self.others = {}, set()
        # The expressions that make a list of several elements which become a heap at once.
        self.made = set()

    def turn(self, classes):
        """Makes queues of them in all of the program's Core; says whether there are any."""
        self.look(classes, None)
        self.heaps = {k: t for k, t in self.heaps.items() if k not in self.others and self.ordered(self.types.arg(t))}
        if self.heaps:
            self.rewrite(classes)
            for t in self.heaps.values():
                t.con = "deque"
        return bool(self.heaps)

    def root(self, e):
        """The list that the expression gives, by its type."""
        t = isinstance(e, dict) and e.get("t")
        t = isinstance(t, T) and self.types.find(t)
        return t if t and t.con == "list" else None

    def ordered(self, t):
        t = self.types.find(t)
        return t.con in ORDERED or t.con == "tuple" and all(map(self.ordered, t.args))

    # ---- finding them

    def look(self, x, into):
        if isinstance(x, (list, tuple)):
            for i, v in enumerate(x):
                if i and self.becomes_heap(x[i - 1], v):
                    self.made.add(id(self.value(x[i - 1])))
                self.look(v, into)
        elif isinstance(x, dict):
            if isinstance(x.get("t"), T) and "k" in x:
                self.expression(x)
            for v in x.values():
                self.look(v, into)

    @staticmethod
    def value(s):
        """What the statement puts into a local or a field."""
        k = s.get("k") if isinstance(s, dict) else None
        if isinstance(k, dict) and "Let" in k:
            return k["Let"]["init"]
        e = k["Expr"]["k"] if isinstance(k, dict) and isinstance(k.get("Expr"), dict) else None
        return e["Assign"]["value"] if isinstance(e, dict) and "Assign" in e else None

    def becomes_heap(self, before, s):
        """Whether `s` makes a heap of the list that the statement before it puts somewhere."""
        value = self.value(before)
        k = s.get("k") if isinstance(s, dict) and "l" in s else None
        op = k["Expr"]["k"] if value and isinstance(k, dict) and isinstance(k.get("Expr"), dict) else None
        return isinstance(op, dict) and "Op" in op and op["Op"][0] == "list.heap_make" \
            and self.root(value) is not None and self.root(value) is self.root(op["Op"][1][0])

    def expression(self, e):
        self.nested(e["t"])
        name, args = e["k"]["Op"] if isinstance(e["k"], dict) and "Op" in e["k"] else (None, [])
        for i, a in enumerate(args):
            t = self.root(a)
            if t is None:
                continue
            least = name == "list.at" and args[1]["k"] == {"Int": 0}
            if name in ("list.heap_push", "list.heap_pop"):
                self.heaps[id(t)] = t
            if i or not (name in MILD or least):
                self.others.add(id(t))
        made = name and self.root(e)
        if made and id(e) not in self.made and not (name == "list.new" or name == "list.with" and len(args) == 1):
            self.others.add(id(made))

    def nested(self, t):
        """A list that is inside of something else can be seen there."""
        t = self.types.find(t)
        for a in t.args:
            a = self.types.find(a)
            if a.con == "list":
                self.others.add(id(a))
            self.nested(a)

    # ---- writing them

    def heap(self, e):
        t = self.root(e)
        return t is not None and id(t) in self.heaps

    def rewrite(self, x):
        if isinstance(x, dict):
            for k, v in x.items():
                if isinstance(v, list):
                    x[k] = [s for s in v if not self.empty(s)]
                self.rewrite(x[k])
            k = x.get("k")
            if isinstance(x.get("t"), T) and isinstance(k, dict) and "Op" in k:
                name, args = k["Op"]
                if args and self.heap(args[0]) and name in QUEUES:
                    k["Op"] = [QUEUES[name], args[:1] if name == "list.at" else args]
                elif self.heap(x):
                    given = T("list", self.types.find(x["t"]).args)
                    k["Op"] = ["heap.new", []] if name == "list.new" else ["heap.copy", [{**x, "t": given, "k": {"Op": [name, args]}}]]
        elif isinstance(x, list):
            for v in x:
                self.rewrite(v)

    def empty(self, s):
        """A list that becomes a heap is one from the start."""
        k = s.get("k") if isinstance(s, dict) else None
        e = k.get("Expr") if isinstance(k, dict) else None
        return isinstance(e, dict) and isinstance(e.get("k"), dict) and "Op" in e["k"] and e["k"]["Op"][0] == "list.heap_make" \
            and self.heap(e["k"]["Op"][1][0])
