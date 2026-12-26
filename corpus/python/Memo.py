"""Dynamic programming, with memos kept in several ways."""
from functools import lru_cache


@lru_cache(maxsize=None)
def ways(n, coins):
    if n == 0:
        return 1
    if n < 0 or not coins:
        return 0
    return ways(n - coins[0], coins) + ways(n, coins[1:])


def collatz(n, memo={1: 1}):
    if n not in memo:
        memo[n] = 1 + collatz(n // 2 if n % 2 == 0 else 3 * n + 1)
    return memo[n]


def edit_distance(a, b):
    @lru_cache(None)
    def go(i, j):
        if i == len(a):
            return len(b) - j
        if j == len(b):
            return len(a) - i
        if a[i] == b[j]:
            return go(i + 1, j + 1)
        return 1 + min(go(i + 1, j), go(i, j + 1), go(i + 1, j + 1))

    return go(0, 0)


def lcs(a, b):
    table = [[0] * (len(b) + 1) for _ in range(len(a) + 1)]
    for i, x in enumerate(a):
        for j, y in enumerate(b):
            if x == y:
                table[i + 1][j + 1] = table[i][j] + 1
            else:
                table[i + 1][j + 1] = max(table[i][j + 1], table[i + 1][j])
    out = []
    i, j = len(a), len(b)
    while i > 0 and j > 0:
        if a[i - 1] == b[j - 1]:
            out.append(a[i - 1])
            i -= 1
            j -= 1
        elif table[i - 1][j] >= table[i][j - 1]:
            i -= 1
        else:
            j -= 1
    return "".join(out[::-1])


def knapsack(items, capacity):
    best = {0: (0, [])}
    for name, weight, value in items:
        for used, (total, chosen) in list(best.items()):
            new = used + weight
            if new <= capacity and (new not in best or best[new][0] < total + value):
                best[new] = (total + value, chosen + [name])
    return max(best.values())


def partitions(n):
    memo = {}

    def count(n, largest):
        if n == 0:
            return 1
        if (n, largest) in memo:
            return memo[n, largest]
        result = 0
        for part in range(1, min(n, largest) + 1):
            result += count(n - part, part)
        memo[n, largest] = result
        return result

    return count(n, n)


def make_counter(step):
    count = 0

    def bump():
        nonlocal count
        count += step
        return count

    return bump


if __name__ == "__main__":
    print(ways(100, (50, 20, 10, 5, 2, 1)))
    longest = max(range(1, 1000), key=collatz)
    print(longest, collatz(longest))
    print(edit_distance("kitten", "sitting"), edit_distance("", "abc"))
    print(lcs("AGGTAB", "GXTXAYB"))
    print(knapsack([("lamp", 3, 40), ("book", 1, 15), ("tent", 5, 70), ("rope", 2, 25)], 7))
    print([partitions(n) for n in range(1, 11)])
    bump = make_counter(3)
    bump()
    bump()
    print(bump())
