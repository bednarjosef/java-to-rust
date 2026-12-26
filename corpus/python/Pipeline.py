"""Orders are read, checked and summed by generators; what is wrong with one is told."""
import heapq
import random
import re
import statistics
from collections import Counter, defaultdict, deque
from dataclasses import dataclass, field
from itertools import chain, combinations, permutations, product
from typing import Iterator, NamedTuple

TEXT = """
# id, who, what, count, price
1, ann, pen, 3, 1.50
2, bob, ink, x, 9.00
3, cid, pad, 2, 4.25
4, ann, ink, 1, 9.00

5, bob, pen, -4, 1.50
6, eve, cup, 7, 3.00
"""


class Line(NamedTuple):
    number: int
    text: str


class BadOrder(ValueError):
    def __init__(self, line: Line, why: str):
        super().__init__(f"line {line.number}: {why}")
        self.line = line


@dataclass(order=True)
class Order:
    total: float = field(init=False)
    number: int
    who: str
    what: str
    count: int
    price: float
    notes: list[str] = field(default_factory=list, compare=False)

    def __post_init__(self):
        self.total = round(self.count * self.price, 2)


def lines(text: str) -> Iterator[Line]:
    for i, line in enumerate(text.splitlines()):
        line = line.split("#")[0].strip()
        if not line:
            continue
        yield Line(i, line)


def parse(line: Line) -> Order:
    number, who, what, count, price = [p.strip() for p in line.text.split(",")]
    if not re.fullmatch(r"-?\d+", count):
        raise BadOrder(line, f"{count!r} is no count")
    order = Order(int(number), who, what, int(count), float(price))
    if order.count < 0:
        raise BadOrder(line, "a count below zero")
    return order


def orders(text: str, wrong: list[str]) -> Iterator[Order]:
    for line in lines(text):
        try:
            yield parse(line)
        except BadOrder as e:
            wrong.append(str(e))
        finally:
            seen["lines"] += 1


seen = Counter()


def running(values):
    total = 0
    for v in values:
        total += v
        yield total


def fib():
    a, b = 0, 1
    while True:
        yield a
        a, b = b, a + b


def layers(graph, start):
    queue, depth = deque([start]), {start: 0}
    while queue:
        node = queue.popleft()
        for other in graph[node]:
            if other not in depth:
                depth[other] = depth[node] + 1
                queue.append(other)
    return depth


def merged(*runs):
    heap = [(run[0], i, 0) for i, run in enumerate(runs) if run]
    heapq.heapify(heap)
    while heap:
        value, i, at = heapq.heappop(heap)
        yield value
        if at + 1 < len(runs[i]):
            heapq.heappush(heap, (runs[i][at + 1], i, at + 1))


def main():
    wrong = []
    good = list(orders(TEXT, wrong))
    print(len(good), wrong, seen["lines"], seen["none"])
    by_who = defaultdict(list)
    for o in good:
        by_who[o.who].append(o)
    for who, theirs in sorted(by_who.items(), key=lambda kv: (-sum(o.total for o in kv[1]), kv[0])):
        print(f"{who:<5}|{sum(o.total for o in theirs):>8.2f}|{', '.join(o.what for o in theirs):^12}|")
    print(max(good).what, min(good, key=lambda o: o.price).number, sorted(good)[0].who)
    print(list(running(o.count for o in good)))
    first = []
    for n in fib():
        if n > 60:
            break
        first.append(n)
    print(first[::-1], first[-3:], first[2:-2:3], -7 // 2, -7 % 3, divmod(-7, 2), 2 ** 10, 7 / 2)
    graph = {"a": ["b", "c"], "b": ["d"], "c": ["d", "e"], "d": [], "e": ["a"]}
    print(layers(graph, "a"))
    print(list(merged([1, 4, 9], [], [2, 3], [0, 10])))
    print([a + b for a, b in combinations("xyz", 2)], len(list(permutations(range(4)))), sum(a * b for a, b in product([1, 2], [3, 4])))
    print(list(chain([1], (2, 3), range(4, 6))), statistics.median([3, 1, 2, 10]), f"{statistics.pstdev([1, 2, 3, 4]):.4f}")
    random.seed(42)
    print([random.randint(1, 6) for _ in range(8)], random.choice("abc"), f"{random.random():.6f}")
    items = list(range(6))
    random.shuffle(items)
    print(items)
    words = Counter("the cat and the dog and the bird".split())
    print(words.most_common(2), sum(words.values()))
    print(re.sub(r"(\w+)@(\w+)", r"\2 at \1", "me@home you@work"), re.findall(r"\d+", "a1b22c333"))
    grid = [[0] * 3 for _ in range(2)]
    grid[1][-1] = 5
    print(grid, any(map(any, grid)), list(map(sum, grid)))


main()
