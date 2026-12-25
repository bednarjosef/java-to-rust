"""Text processing: ciphers, wrapping, runs, tables."""
from typing import Callable

PARAGRAPH = ("Beautiful is better than ugly. Explicit is better than implicit. Simple is better than complex. "
             "Complex is better than complicated. Flat is better than nested. Sparse is better than dense.")


def caesar(text: str, shift: int) -> str:
    out = []
    for c in text:
        if c.isupper():
            out.append(chr((ord(c) - ord("A") + shift) % 26 + ord("A")))
        elif c.islower():
            out.append(chr((ord(c) - ord("a") + shift) % 26 + ord("a")))
        else:
            out.append(c)
    return "".join(out)


def vigenere(text: str, key: str) -> str:
    out = ""
    i = 0
    for c in text:
        if c.isalpha():
            shift = ord(key[i % len(key)]) - ord("a")
            out += caesar(c, shift)
            i += 1
        else:
            out += c
    return out


def wrap(text: str, width: int) -> list[str]:
    lines: list[str] = []
    line = ""
    for word in text.split():
        if line and len(line) + 1 + len(word) > width:
            lines.append(line)
            line = word
        else:
            line = f"{line} {word}" if line else word
    if line:
        lines.append(line)
    return lines


def justify(line: str, width: int) -> str:
    words = line.split(" ")
    if len(words) == 1:
        return line
    spaces = width - sum(len(w) for w in words)
    each, more = divmod(spaces, len(words) - 1)
    out = words[0]
    for i, w in enumerate(words[1:]):
        out += " " * (each + (1 if i < more else 0)) + w
    return out


def runs(text: str) -> list[tuple[str, int]]:
    out: list[tuple[str, int]] = []
    for c in text:
        if out and out[-1][0] == c:
            out[-1] = (c, out[-1][1] + 1)
        else:
            out.append((c, 1))
    return out


def palindrome(text: str) -> bool:
    letters = [c for c in text.lower() if c.isalnum()]
    return letters == letters[::-1]


def table(rows: list[list[str]]) -> str:
    widths = [max(len(row[i]) for row in rows) for i in range(len(rows[0]))]
    lines = [" | ".join(cell.ljust(w) for cell, w in zip(row, widths)).rstrip() for row in rows]
    lines.insert(1, "-+-".join("-" * w for w in widths))
    return "\n".join(lines)


def apply(steps: list[Callable[[str], str]], text: str) -> str:
    for step in steps:
        text = step(text)
    return text


def main() -> None:
    secret = caesar("Hello, World!", 3)
    print(secret, caesar(secret, -3), vigenere("attack at dawn", "lemon"))
    for line in wrap(PARAGRAPH, 34):
        print(f"|{justify(line, 34)}|{len(line):3}")
    packed = runs("aaabccddddd")
    print(packed, "".join(f"{c}{n}" if n > 1 else c for c, n in packed))
    print("".join(c * n for c, n in packed) == "aaabccddddd")
    for text in ("A man, a plan, a canal: Panama", "Not one"):
        print(text, palindrome(text))
    print(table([["name", "price", "stock"], ["apple", "0.50", "120"], ["watermelon", "3.00", "7"]]))
    print(apply([str.strip, lambda t: t.replace("  ", " "), lambda t: t.upper()], "  two  spaces  "))
    print("a,b,,c".split(","), " x  y ".split(), "k=v=w".split("=", 1), "one\ntwo".splitlines())
    print("Title Case me".title(), "abc".center(9, "*"), "42".zfill(5), "x".join(["1", "2", "3"]), repr("tab\t"))
    print("abc" < "abd", "Z" < "a", max("hello"), min("hello"), sorted("hello"), "hello".startswith("he"))


main()
