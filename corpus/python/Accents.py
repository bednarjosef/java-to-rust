"""Texts with characters of any size: their length, positions and slices count characters."""


def initials(name: str) -> str:
    return ".".join(word[0] for word in name.split()) + "."


def count(text: str) -> dict[str, int]:
    seen: dict[str, int] = {}
    for c in text:
        seen[c] = seen.get(c, 0) + 1
    return seen


def main() -> None:
    s = "naïve café"
    print(len(s), s[2], s[-1], s[::-1], s[2:5], s[-4:], s[:3] + "!")
    print(s.find("c"), s.index("é"), s.find("x"), s.count("a"), "é" in s, s.replace("é", "e"))
    print(initials("Émile Zola"), initials("Αριστοτέλης ο Σταγειρίτης"))
    print(count("größe ist größe"))
    words = ["été", "eté", "zèbre", "ähre", "apfel"]
    print(sorted(words), max(words), [len(w) for w in words])
    for w in words:
        print(f"{w:>7}|{w:<7}|{w:^7}|{w.ljust(6, '·')}")
    for i, c in enumerate("a€𝄞"):
        print(i, c, ord(c), chr(ord(c) + 1))
    text = "日本語のテキスト"
    print([text[i:i + 3] for i in range(0, len(text), 3)], text[len(text) // 2])


main()
