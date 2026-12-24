"""Primes, factors and a few numbers that are made of them."""


def primes_below(limit: int) -> list[int]:
    sieve = [True] * limit
    found = []
    for n in range(2, limit):
        if sieve[n]:
            found.append(n)
            for m in range(n * n, limit, n):
                sieve[m] = False
    return found


def factors(n: int) -> dict[int, int]:
    out: dict[int, int] = {}
    p = 2
    while p * p <= n:
        while n % p == 0:
            out[p] = out.get(p, 0) + 1
            n //= p
        p += 1
    if n > 1:
        out[n] = out.get(n, 0) + 1
    return out


def totient(n: int) -> int:
    result = n
    for p in factors(n):
        result -= result // p
    return result


def is_perfect(n: int) -> bool:
    return n > 1 and sum(d for d in range(1, n) if n % d == 0) == n


def gcd(a: int, b: int) -> int:
    while b:
        a, b = b, a % b
    return a


def collatz(n: int) -> list[int]:
    steps = [n]
    while n != 1:
        n = n // 2 if n % 2 == 0 else 3 * n + 1
        steps.append(n)
    return steps


def main() -> None:
    ps = primes_below(60)
    print(ps, len(ps), sum(ps))
    print(f"last: {ps[-1]}, the three before it: {ps[-4:-1]}")
    for n in (12, 97, 360, 1001):
        parts = factors(n)
        text = " * ".join(f"{p}^{k}" if k > 1 else str(p) for p, k in parts.items())
        print(f"{n:>5} = {text}  phi={totient(n)}")
    print([n for n in range(1, 1000) if is_perfect(n)])
    print(factors(5040))
    print(gcd(1071, 462), gcd(17, 5))
    longest = max(range(1, 200), key=lambda n: len(collatz(n)))
    print(longest, len(collatz(longest)), max(collatz(longest)))
    for a, b in [(7, 3), (-7, 3), (7, -3), (-7, -3)]:
        print(a // b, a % b, divmod(a, b), a / b)
    print(-7 // 2, -7 % 5, 2 ** 40, pow(3, 200, 1000007))


main()
