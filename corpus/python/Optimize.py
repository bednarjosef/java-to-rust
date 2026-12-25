"""Dynamic programming and backtracking."""

def knapsack(items: list[tuple[str, int, int]], capacity: int) -> tuple[int, list[str]]:
    best = [[0] * (capacity + 1) for _ in range(len(items) + 1)]
    for i, (_, weight, value) in enumerate(items, 1):
        for w in range(capacity + 1):
            best[i][w] = best[i - 1][w]
            if weight <= w and best[i - 1][w - weight] + value > best[i][w]:
                best[i][w] = best[i - 1][w - weight] + value
    chosen = []
    w = capacity
    for i in range(len(items), 0, -1):
        if best[i][w] != best[i - 1][w]:
            chosen.append(items[i - 1][0])
            w -= items[i - 1][1]
    return best[-1][-1], chosen[::-1]


def common(a: str, b: str) -> str:
    lengths = [[0] * (len(b) + 1) for _ in range(len(a) + 1)]
    for i in range(1, len(a) + 1):
        for j in range(1, len(b) + 1):
            if a[i - 1] == b[j - 1]:
                lengths[i][j] = lengths[i - 1][j - 1] + 1
            else:
                lengths[i][j] = max(lengths[i - 1][j], lengths[i][j - 1])
    out = []
    i, j = len(a), len(b)
    while i > 0 and j > 0:
        if a[i - 1] == b[j - 1]:
            out.append(a[i - 1])
            i -= 1
            j -= 1
        elif lengths[i - 1][j] >= lengths[i][j - 1]:
            i -= 1
        else:
            j -= 1
    return "".join(reversed(out))


def distance(a: str, b: str) -> int:
    before = list(range(len(b) + 1))
    for i, x in enumerate(a, 1):
        now = [i]
        for j, y in enumerate(b, 1):
            now.append(min(before[j] + 1, now[j - 1] + 1, before[j - 1] + (x != y)))
        before = now
    return before[-1]


def ways(coins: list[int], amount: int) -> int:
    counts = [1] + [0] * amount
    for coin in coins:
        for a in range(coin, amount + 1):
            counts[a] += counts[a - coin]
    return counts[amount]


def fibonacci(n: int, memo: dict[int, int]) -> int:
    if n < 2:
        return n
    if n not in memo:
        memo[n] = fibonacci(n - 1, memo) + fibonacci(n - 2, memo)
    return memo[n]


def queens(n: int, row: int, columns: list[int], found: list[list[int]]) -> None:
    if row == n:
        found.append(columns[:])
        return
    for c in range(n):
        if all(c != other and abs(c - other) != row - r for r, other in enumerate(columns)):
            columns.append(c)
            queens(n, row + 1, columns, found)
            columns.pop()


def permutations(items: list[str]) -> list[list[str]]:
    if len(items) <= 1:
        return [items]
    out = []
    for i in range(len(items)):
        for rest in permutations(items[:i] + items[i + 1:]):
            out.append([items[i]] + rest)
    return out


def main() -> None:
    print(knapsack([("tent", 7, 9), ("stove", 3, 5), ("rope", 2, 3), ("camera", 4, 6), ("book", 1, 1)], 10))
    print(common("AGGTAB", "GXTXAYB"), distance("kitten", "sitting"), distance("", "abc"))
    print(ways([1, 5, 10, 25, 50], 100), ways([2], 3))
    memo: dict[int, int] = {}
    print(fibonacci(80, memo), len(memo))
    found: list[list[int]] = []
    queens(6, 0, [], found)
    print(len(found), found[0])
    for c in found[0]:
        print("." * c + "Q" + "." * (5 - c))
    print(["".join(p) for p in permutations(list("abc"))])


main()
