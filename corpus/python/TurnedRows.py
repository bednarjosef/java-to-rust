m = [[1, 2, 3], [4, 5, 6]]
t = [list(r) for r in zip(*m)]
print(t, [sum(r) for r in t], sum(map(sum, m)))
print(max(max(r) for r in m), any(5 in r for r in m), all(x > 0 for r in m for x in r))
flat = [x for r in m for x in r if x % 2]
print(flat[::-1], flat[-2:], flat[1:-1])
