#!/usr/bin/env python3
"""Gives javac's packages other names, so that its sources are a program like any other:
rename.py DIR INTO, where DIR has the sources of the JDK's modules `jdk.compiler` and `java.compiler`."""
import pathlib, re, sys

NAMES = [("com.sun.tools.javac", "jc.tools.javac"), ("com.sun.source", "jc.source"),
         ("com.sun.tools.doclint", "jc.tools.doclint"), ("javax.tools", "jc.xtools"),
         ("javax.lang.model", "jc.lang.model"), ("javax.annotation.processing", "jc.processing")]

source, into = map(pathlib.Path, sys.argv[1:])
for file in source.rglob("*.java"):
    if file.name == "module-info.java":
        continue
    text = file.read_text(encoding="utf-8")
    for old, new in NAMES:
        text = re.sub(r"(?<![\w.])" + re.escape(old) + r"\b", new, text)
    package = re.search(r"^package\s+([\w.]+)\s*;", text, re.M)
    place = into.joinpath(*(package[1].split(".") if package else []))
    place.mkdir(parents=True, exist_ok=True)
    (place / file.name).write_text(text, encoding="utf-8")
