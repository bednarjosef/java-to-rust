from functools import total_ordering
@total_ordering
class Ver:
    def __init__(self, s): self.parts = tuple(int(p) for p in s.split("."))
    def __eq__(self, o): return self.parts == o.parts
    def __lt__(self, o): return self.parts < o.parts
    def __str__(self): return ".".join(map(str, self.parts))
vs = [Ver("1.10"), Ver("1.2"), Ver("0.9.1")]
print([str(v) for v in sorted(vs)], max(vs), Ver("1.2") >= Ver("1.1"))
