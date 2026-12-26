"""A command-line tool that counts words, lines and letters of what it reads."""
import argparse
import string
import sys


def words_of(text):
    for raw in text.split():
        word = raw.strip(string.punctuation).lower()
        if word:
            yield word


def count(items):
    counts = {}
    for item in items:
        if item in counts:
            counts[item] += 1
        else:
            counts[item] = 1
    return counts


def histogram(counts, top, width=30):
    ranked = sorted(counts.items(), key=lambda kv: (-kv[1], kv[0]))[:top]
    if not ranked:
        return
    most = ranked[0][1]
    longest = max(len(w) for w, _ in ranked)
    for word, n in ranked:
        print(f"{word:>{longest}} | {'*' * round(n / most * width)} {n}")


def parse_args(argv):
    parser = argparse.ArgumentParser(description="Counts words.")
    parser.add_argument("title", nargs="?", default="stdin")
    parser.add_argument("-n", "--top", type=int, default=5, help="how many words to show")
    parser.add_argument("--letters", action="store_true")
    parser.add_argument("--min-length", type=int, default=1)
    return parser.parse_args(argv)


def main(argv=None):
    args = parse_args(argv)
    text = sys.stdin.read()
    lines = text.splitlines()
    words = [w for w in words_of(text) if len(w) >= args.min_length]
    print(f"{args.title}: {len(lines)} lines, {len(words)} words, {len(set(words))} different")
    histogram(count(words), args.top)
    if args.letters:
        letters = count(c for w in words for c in w if c in string.ascii_lowercase)
        print(" ".join(f"{c}{letters[c]}" for c in sorted(letters)))
        missing = [c for c in string.ascii_lowercase if c not in letters]
        print("missing:", "".join(missing) if missing else "none")
    return 0 if words else 1


if __name__ == "__main__":
    sys.exit(main())
