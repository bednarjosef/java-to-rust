class V:
    def __init__(self, x, y):
        self.x, self.y = x, y
    def __add__(self, o): return V(self.x + o.x, self.y + o.y)
    def __mul__(self, k): return V(self.x * k, self.y * k)
    __rmul__ = __mul__
    def __neg__(self): return V(-self.x, -self.y)
    def __eq__(self, o): return isinstance(o, V) and (self.x, self.y) == (o.x, o.y)
    def __hash__(self): return hash((self.x, self.y))
    def __repr__(self): return f"V({self.x}, {self.y})"
    def __getitem__(self, i): return (self.x, self.y)[i]
    def __abs__(self): return (self.x ** 2 + self.y ** 2) ** 0.5
a = V(1, 2)
print(a, 2 * a, -a, a == V(1, 2), abs(V(3, 4)), len({a, V(1, 2)}), a[0])
