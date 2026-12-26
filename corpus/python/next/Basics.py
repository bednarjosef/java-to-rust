# little exercises, all in one file
from datetime import date


def fizzbuzz(n):
    for i in range(1, n + 1):
        out = ""
        if i % 3 == 0:
            out += "Fizz"
        if i % 5 == 0:
            out += "Buzz"
        print(out or i, end=" ")
    print()


def to_roman(n):
    values = [1000, 900, 500, 400, 100, 90, 50, 40, 10, 9, 5, 4, 1]
    symbols = ["M", "CM", "D", "CD", "C", "XC", "L", "XL", "X", "IX", "V", "IV", "I"]
    roman = ""
    for value, symbol in zip(values, symbols):
        while n >= value:
            roman += symbol
            n -= value
    return roman


def from_roman(text):
    digits = {"I": 1, "V": 5, "X": 10, "L": 50, "C": 100, "D": 500, "M": 1000}
    total = 0
    for i in range(len(text)):
        value = digits[text[i]]
        if i + 1 < len(text) and digits[text[i + 1]] > value:
            total -= value
        else:
            total += value
    return total


def primes(limit):
    sieve = [True] * (limit + 1)
    sieve[0] = sieve[1] = False
    for i in range(2, int(limit ** 0.5) + 1):
        if sieve[i]:
            for j in range(i * i, limit + 1, i):
                sieve[j] = False
    return [i for i, prime in enumerate(sieve) if prime]


def flatten(rows):
    return [x for row in rows for x in row]


def chunks(items, size):
    for i in range(0, len(items), size):
        yield items[i:i + size]


def is_palindrome(s):
    s = "".join(ch.lower() for ch in s if ch.isalnum())
    return s == s[::-1]


def rotate(items, k):
    k %= len(items)
    return items[-k:] + items[:-k]


def quicksort(items):
    if len(items) <= 1:
        return items
    pivot, *rest = items
    smaller = [x for x in rest if x < pivot]
    larger = [x for x in rest if x >= pivot]
    return quicksort(smaller) + [pivot] + quicksort(larger)


def binary_search(items, target):
    low, high = 0, len(items) - 1
    while low <= high:
        mid = (low + high) // 2
        if items[mid] == target:
            return mid
        if items[mid] < target:
            low = mid + 1
        else:
            high = mid - 1
    return -1


def compress(text):
    result = []
    previous, run = None, 0
    for ch in text + "\0":
        if ch == previous:
            run += 1
            continue
        if previous is not None:
            result.append(previous + (str(run) if run > 1 else ""))
        previous, run = ch, 1
    return "".join(result)


fizzbuzz(16)
print(to_roman(1994), from_roman("MCMXCIV"), all(from_roman(to_roman(i)) == i for i in range(1, 500)))
print(primes(50))
print(flatten([[1, 2], [], [3]]), list(chunks([1, 2, 3, 4, 5], 2)))
print(is_palindrome("A man, a plan, a canal: Panama"), is_palindrome("no"))
print(rotate([1, 2, 3, 4, 5], 2), rotate(["a", "b", "c"], 1))
print(quicksort([3, 6, 1, 8, 2, 9, 2]))
print(binary_search([1, 3, 5, 7, 9], 7), binary_search([1, 3, 5], 4))
print(compress("aaabccddddd"))
squares = {n: n * n for n in range(5)}
squares[10] = 100
print(squares, sum(squares.values()))
first, second, *others = "one two three four".split()
print(first, second, others)
matrix = [[1, 2, 3], [4, 5, 6]]
print([list(row) for row in zip(*matrix)])
celsius = [0, 21.5, 100]
print(list(map(lambda c: c * 9 / 5 + 32, celsius)))
x, y = 10, 3
print(x / y, x // y, x % y, x ** y, -x // y, -x % y, divmod(x, y))
print("%5.2f|%-6s|%04d" % (3.14159, "ab", 42), "{:>8}|{:^7}|{:,}".format("right", "mid", 1234567))
print("a-b-c".split("-"), "-".join(["x", "y"]), "hello world".title(), "abc".find("z"), "banana".count("an"))
print(1 < x < 20, not x, x and y, 0 or "default", None is None)
