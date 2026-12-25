"""Counts words, letters and lines of a text."""
from collections import Counter, defaultdict

TEXT = """It was the best of times, it was the worst of times,
it was the age of wisdom, it was the age of foolishness,
it was the epoch of belief, it was the epoch of incredulity,

it was the season of Light, it was the season of Darkness."""

STOP = {"the", "of", "it", "was"}


def words(text: str) -> list[str]:
    out = []
    for line in text.splitlines():
        for word in line.split():
            clean = word.strip(".,;:!?").lower()
            if clean:
                out.append(clean)
    return out


def main() -> None:
    all_words = words(TEXT)
    counts: dict[str, int] = {}
    for w in all_words:
        counts[w] = counts.get(w, 0) + 1
    ranked = sorted(counts.items(), key=lambda item: (-item[1], item[0]))
    for word, n in ranked[:6]:
        print(f"{word:<8}{n:>3} {'#' * n}")
    print(len(all_words), len(counts))

    by_length: dict[int, list[str]] = defaultdict(list)
    for w in counts:
        if w not in STOP:
            by_length[len(w)].append(w)
    for size in sorted(by_length):
        print(size, sorted(by_length[size]))

    letters = Counter(c for c in TEXT.lower() if c.isalpha())
    print(letters.most_common(4))
    print(letters["z"], letters["e"])

    longest = max(all_words, key=len)
    print(longest, longest[::-1], longest.title(), longest[2:5], longest[-3:])
    print("-".join(sorted(set(all_words) - STOP)))
    print([len(line) for line in TEXT.split("\n")])
    print(any(w.endswith("ness") for w in all_words), all(len(w) > 1 for w in all_words))
    print(repr("it's"), repr('say "hi"\n'), ["a'b", "c\\d"])


main()
