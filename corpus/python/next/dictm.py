d = {"b": 2, "a": 1}

print(sorted(d), sorted(d.items(), key=lambda kv: kv[1]), d.get("z", 0), "a" in d, d.pop("a"), d)
d.update({"x": 9}); d.update(y=3)
print({v: k for k, v in d.items()}, max(d, key=d.get), sum(d.values()), dict(zip("ab", [1, 2])), {**d, "q": 0})
for i, (k, v) in enumerate(sorted(d.items()), 1):
    print(i, k, v)
del d["x"]
print(list(d), len(d), d == {"b": 2, "y": 3}, min(d.items()))
