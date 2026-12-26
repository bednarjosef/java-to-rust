#!/usr/bin/env python3
"""Reads one Python program and prints it as Core, the JSON that `crates/central/src/ir.rs` reads.

    python3 frontends/python/python_frontend.py PROGRAM.py
    python3 frontends/python/python_frontend.py --batch DIR PROGRAM.py ...    # DIR/PROGRAM.json, or .err

What it does not translate it refuses with a message that names the construct and its line.
"""
import ast
import pathlib
import sys
import traceback

from output import Output, in_hex
from program import Declared
from scopes import Refused
from shapes import Again, Types

sys.setrecursionlimit(20_000)


def core(file):
    text = file.read_text()
    try:
        tree = ast.parse(text)
    except SyntaxError as e:
        raise Refused(ast.Pass(lineno=e.lineno or 0), f"not Python: {e.msg}") from e
    types = Types()
    while True:
        # An empty dict or `None` can say later what it is: then everything is read again.
        types.start()
        try:
            return Output(Declared(tree, types), file, text).program(in_hex(tree, text))
        except Again:
            continue


def main():
    args = sys.argv[1:]
    if args[:1] == ["--batch"]:
        out = pathlib.Path(args[1])
        for name in args[2:]:
            file = pathlib.Path(name)
            try:
                (out / f"{file.stem}.json").write_text(core(file))
            except Refused as e:
                (out / f"{file.stem}.err").write_text(f"line {e.line}: {e}\n")
            except Exception as e:  # The others are still to be read.
                (out / f"{file.stem}.err").write_text(f"{e!r}\n{traceback.format_exc()}")
        return
    try:
        print(core(pathlib.Path(args[0])))
    except Refused as e:
        sys.exit(f"{args[0]}:{e.line}: {e}")


main()
