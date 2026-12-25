"""Sorting algorithms by hand, and a binary search."""


def insertion(values: list[int]) -> list[int]:
    out = values[:]
    for i in range(1, len(out)):
        x = out[i]
        j = i - 1
        while j >= 0 and out[j] > x:
            out[j + 1] = out[j]
            j -= 1
        out[j + 1] = x
    return out


def merge(a: list[int], b: list[int]) -> list[int]:
    out = []
    i = j = 0
    while i < len(a) and j < len(b):
        if a[i] <= b[j]:
            out.append(a[i])
            i += 1
        else:
            out.append(b[j])
            j += 1
    return out + a[i:] + b[j:]


def merge_sort(values: list[int]) -> list[int]:
    if len(values) < 2:
        return values
    middle = len(values) // 2
    return merge(merge_sort(values[:middle]), merge_sort(values[middle:]))


def partition(values: list[int], low: int, high: int) -> int:
    pivot = values[high]
    i = low
    for j in range(low, high):
        if values[j] < pivot:
            values[i], values[j] = values[j], values[i]
            i += 1
    values[i], values[high] = values[high], values[i]
    return i


def quick_sort(values: list[int], low: int, high: int) -> None:
    if low < high:
        p = partition(values, low, high)
        quick_sort(values, low, p - 1)
        quick_sort(values, p + 1, high)


def sift(values: list[int], root: int, end: int) -> None:
    while 2 * root + 1 < end:
        child = 2 * root + 1
        if child + 1 < end and values[child] < values[child + 1]:
            child += 1
        if values[root] >= values[child]:
            return
        values[root], values[child] = values[child], values[root]
        root = child


def heap_sort(values: list[int]) -> None:
    n = len(values)
    for root in range(n // 2 - 1, -1, -1):
        sift(values, root, n)
    for end in range(n - 1, 0, -1):
        values[0], values[end] = values[end], values[0]
        sift(values, 0, end)


def counting_sort(values: list[int]) -> list[int]:
    counts = [0] * (max(values) + 1)
    for v in values:
        counts[v] += 1
    out: list[int] = []
    for v, n in enumerate(counts):
        out.extend([v] * n)
    return out


def search(values: list[int], x: int) -> int:
    low, high = 0, len(values)
    while low < high:
        middle = (low + high) // 2
        if values[middle] < x:
            low = middle + 1
        else:
            high = middle
    return low if low < len(values) and values[low] == x else -1


def numbers(n: int) -> list[int]:
    out = []
    x = 7
    for _ in range(n):
        x = x * 48271 % 2147483647
        out.append(x % 100)
    return out


def main() -> None:
    given = numbers(25)
    print(given)
    want = sorted(given)
    print(want == insertion(given), want == merge_sort(given), want == counting_sort(given))
    a, b = given[:], given[:]
    quick_sort(a, 0, len(a) - 1)
    heap_sort(b)
    print(a)
    print(a == want and b == want, given == want)
    print([search(want, x) for x in (want[0], want[-1], want[12], 1000, -1)])
    print(sorted(given, reverse=True)[:5], sorted(given, key=lambda x: (x % 10, -x))[:8])
    words = "the Quick brown fox Jumps over The lazy dog".split()
    print(sorted(words), sorted(words, key=str.lower), sorted(words, key=len, reverse=True))
    words.sort(key=lambda w: w[-1])
    print(words, words[::-1][:2], words[1:-1:3])


main()
