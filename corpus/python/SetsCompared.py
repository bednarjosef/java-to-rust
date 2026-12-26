a, b = {1, 2, 3}, {2, 3, 4}
print(sorted(a | b), sorted(a & b), sorted(a - b), sorted(a ^ b), a <= b, {2} <= a, a.isdisjoint({9}))
a.add(7); a.discard(1); a.update([8, 9]); b -= {4}
print(sorted(a), len(b), 7 in a, frozenset([1, 2]) == {1, 2})
