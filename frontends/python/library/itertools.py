"""Functions of `itertools` that keep something while they go through what they are given."""


def accumulate(iterable, func=lambda a, b: a + b):
    out = []
    for x in iterable:
        out.append(func(out[-1], x) if out else x)
    return out


def batched(iterable, n):
    out = []
    for i, x in enumerate(iterable):
        if i % n == 0:
            out.append([])
        out[-1].append(x)
    return out


def groupby(iterable, key=lambda x: x):
    items = list(iterable)
    keys = [key(x) for x in items]
    groups = []
    start = 0
    for end in range(1, len(items) + 1):
        if end == len(items) or keys[end] != keys[start]:
            groups.append((keys[start], items[start:end]))
            start = end
    return groups


def zip_longest(a, b, fillvalue=None):
    out = []
    for i in range(max(len(a), len(b))):
        out.append((a[i] if i < len(a) else fillvalue, b[i] if i < len(b) else fillvalue))
    return out
