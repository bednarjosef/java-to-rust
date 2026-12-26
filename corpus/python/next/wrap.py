import textwrap
text = "The quick brown fox jumps over the lazy dog and runs away from the angry bear."
print(textwrap.fill(text, 30))
print(textwrap.dedent("""
    a
      b
""").strip())
print(textwrap.shorten(text, 30))
