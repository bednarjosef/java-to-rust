class P:
    def __init__(self, x, y):
        self.x = x
        self.y = y

    def __eq__(self, other):
        return self.x == other.x and self.y == other.y

    def __hash__(self):
        return hash((self.x, self.y))


class Q:
    def __init__(self, name, n):
        self.name = name
        self.n = n

    def __eq__(self, other):
        if not isinstance(other, Q):
            return NotImplemented
        return self.name == other.name

    def __hash__(self):
        return hash(self.name)


seen = {P(1, 2), P(1, 2), P(2, 1)}
print(len(seen), P(1, 2) in seen)
d = {Q("a", 1): 3}
d[Q("a", 2)] = 4
print(len(d), d[Q("a", 5)])
