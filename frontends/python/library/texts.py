"""Methods of `str` for which Rust has no word."""


def partition(text: str, by: str):
    at = text.find(by)
    if at < 0:
        return text, "", ""
    return text[:at], by, text[at + len(by):]


def rpartition(text: str, by: str):
    at = text.rfind(by)
    if at < 0:
        return "", "", text
    return text[:at], by, text[at + len(by):]


def rsplit(text: str, by: str, most: int):
    parts = text.split(by)
    if len(parts) <= most + 1:
        return parts
    first = len(parts) - most
    return [by.join(parts[:first]), *parts[first:]]


def swapcase(text: str):
    return "".join(c.lower() if c.isupper() else c.upper() for c in text)


def expandtabs(text: str, size: int):
    out = ""
    column = 0
    for c in text:
        if c == "\t":
            n = size - column % size
            out += " " * n
            column += n
        else:
            out += c
            column = 0 if c == "\n" else column + 1
    return out
