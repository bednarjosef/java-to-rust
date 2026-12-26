from collections import namedtuple, OrderedDict, ChainMap
Point = namedtuple("Point", ["x", "y"])
p = Point(1, 2)
print(p, p.x + p.y, p._replace(x=5))
x, y = p
print(x, y, p == Point(1, 2), p < Point(2, 0))
od = OrderedDict()
od["b"] = 1
od["a"] = 2
od.move_to_end("b")
print(list(od.items()))
