#!/usr/bin/env python3
"""Measures the programs of corpus/benchmarks/ as Java, as the old translator's Rust and as the
central layer's Rust.

    scripts/central-benchmark.py                       # all of them
    scripts/central-benchmark.py --runs 9 PathFinder   # one, with more runs
    scripts/central-benchmark.py --no-old              # without the old translator

Every program takes its amount of work as its argument. A run has to print what Java prints, or, for
the central layer's Rust, what scripts/central-check.py takes to mean the same. The
table shows, for each side:

- `user`: the processor time in user mode of a whole run, the least of the runs, since other work
  on the machine only ever adds to it. Java's holds its start and what its compiler threads do.
- `warm`: the same for as much work again, once the program is warm: the time of a run with twice
  the work less the time of a run with the work itself.
- `peak`: the most resident memory that the process held, and `peak x2` with twice the work.
- `binary`: the size of the stripped program, built by its own Cargo.toml.
- `lines`: the lines of Java, or of the Rust that was written for it, helpers included.

The old translator is the release (else the debug) build of `java-to-rust` in the target directory
of this checkout or of the main one (OLD_TRANSLATOR names another); it translates whole programs
with the JDK that OLD_JAVA_HOME names, by default /opt/jdk26. Where it refuses a program, its row
says so. Everything written is in target/central-benchmark/NAME.
"""
import argparse
import os
import pathlib
import re
import shutil
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
PROGRAMS = ROOT / "corpus/benchmarks"
OUT = ROOT / "target/central-benchmark"
EXPORTS = [x for p in "api code comp main model tree util".split()
           for x in ("--add-exports", f"jdk.compiler/com.sun.tools.javac.{p}=ALL-UNNAMED")]
ENVIRONMENT = {k: v for k, v in os.environ.items() if k not in ("JAVA_TOOL_OPTIONS", "_JAVA_OPTIONS")}


def run(command, **more):
    return subprocess.run([str(c) for c in command], capture_output=True, text=True, **more)


def need(command, **more):
    made = run(command, **more)
    if made.returncode:
        sys.exit(f"{command[0]}: {made.stderr or made.stdout}")
    return made


def measure(command, amount, runs):
    """The least user time and the least peak of the runs, and what the program printed."""
    seconds, peak, printed = [], [], None
    for _ in range(runs):
        with open(OUT / "stdout", "w+b") as out, open(OUT / "stderr", "w+b") as err:
            whole = [str(c) for c in [OUT / "peak-rss", *command, amount]]
            child = subprocess.Popen(whole, stdin=subprocess.DEVNULL, stdout=out, stderr=err, env=ENVIRONMENT)
            _, status, usage = os.wait4(child.pid, 0)
            child.returncode = os.waitstatus_to_exitcode(status)
            out.seek(0)
            err.seek(0)
            printed, said = out.read(), err.read().decode(errors="replace")
        if child.returncode:
            return None, None, f"exit {child.returncode}: {said[:300]}"
        seconds.append(usage.ru_utime)
        peak.append(int(re.search(r"peak-rss-kb (\d+)", said).group(1)))
    return min(seconds), min(peak), printed


def lines(directory):
    return sum(len(f.read_text().splitlines()) for f in directory.rglob("*.rs"))


def cargo(crate):
    """Builds the project, and gives its program."""
    made = run(["cargo", "build", "--release", "--quiet", "--offline"], cwd=crate, env=ENVIRONMENT)
    if made.returncode:
        return None, first(made.stderr)
    built = [f for f in (crate / "target/release").iterdir() if f.is_file() and os.access(f, os.X_OK)]
    return built[0], None


def first(text):
    said = [l for l in text.splitlines() if l.strip() and not l.startswith("Picked up")]
    return next((l for l in said if "error" in l), said[0] if said else "failed")[:150]


def java(name, work):
    classes = work / "classes"
    shutil.rmtree(classes, ignore_errors=True)
    classes.mkdir(parents=True)
    need(["javac", "-nowarn", "-d", classes, PROGRAMS / f"{name}.java"])
    source = len((PROGRAMS / f"{name}.java").read_text().splitlines())
    return ["java", "-cp", classes, name], source, None


def central(name, work):
    front = OUT / "front-end"
    core = OUT / "core"
    core.mkdir(exist_ok=True)
    made = run(["java", *EXPORTS, "-cp", front, "JavaFrontend", "--strict", "--batch", core, PROGRAMS / f"{name}.java"])
    if not (core / f"{name}.json").exists():
        return None, None, first((core / f"{name}.err").read_text() or made.stderr)
    crate = work / "central"
    made = run([ROOT / "target/debug/central", core / f"{name}.json", "--crate", crate])
    if made.returncode:
        return None, None, first(made.stderr)
    program, error = cargo(crate)
    return program and [program], lines(crate / "src"), error


def alike(name):
    """Whether the check takes the Rust's output to mean the same as Java's."""
    return run([ROOT / "scripts/central-check.py", f"benchmarks/{name}"], cwd=ROOT).returncode == 0


def old_translator():
    if named := os.environ.get("OLD_TRANSLATOR"):
        return pathlib.Path(named)
    main = pathlib.Path(run(["git", "rev-parse", "--git-common-dir"], cwd=ROOT).stdout.strip())
    for target in (ROOT / "target", main.parent / "target"):
        for profile in ("release", "debug"):
            if (target / profile / "java-to-rust").exists():
                return target / profile / "java-to-rust"
    return None


def old(name, work):
    translator = old_translator()
    if not translator:
        return None, None, "it is not built"
    source = work / "source"
    source.mkdir(exist_ok=True)
    shutil.copy(PROGRAMS / f"{name}.java", source)
    home = os.environ.get("OLD_JAVA_HOME", "/opt/jdk26")
    crate = work / "old"
    environment = {**ENVIRONMENT, "JAVA_HOME": home, "PATH": f"{home}/bin:{os.environ['PATH']}",
                   "JAVA_TO_RUST_RUNTIME": str(ROOT / "crates/runtime")}
    made = run([translator, "--main", name, "--source", source, "--jdk", "--crate", crate], env=environment)
    if made.returncode:
        return None, None, first(made.stderr)
    program, error = cargo(crate)
    return program and [program], lines(crate / "src"), error


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("programs", nargs="*")
    parser.add_argument("--runs", type=int, default=5)
    parser.add_argument("--no-old", action="store_true")
    parser.add_argument("--no-java", action="store_true", help="do not time Java; it still says what is right")
    o = parser.parse_args()
    OUT.mkdir(parents=True, exist_ok=True)
    need(["cc", "-O", "-o", OUT / "peak-rss", ROOT / "scripts/peak-rss.c"])
    need(["cargo", "build", "-q", "-p", "central"], cwd=ROOT)
    front = OUT / "front-end"
    front.mkdir(exist_ok=True)
    need(["javac", *EXPORTS, "-nowarn", "-d", front, *sorted((ROOT / "frontends/java").glob("*.java"))])
    print(f"{'':28}{'user':>8}{'warm':>8}{'peak':>10}{'peak x2':>10}{'binary':>10}{'lines':>8}")
    failed = False
    for name in o.programs or sorted(f.stem for f in PROGRAMS.glob("*.java")):
        text = (PROGRAMS / f"{name}.java").read_text()
        amount = int(re.search(r"DEFAULT_\w+ = ([\d_]+)", text).group(1).replace("_", ""))
        work = OUT / name
        work.mkdir(exist_ok=True)
        expected = None
        sides = [("Java", java)] + ([] if o.no_old else [("old translator", old)]) + [("central", central)]
        for side, build in sides:
            command, size, error = build(name, work)
            label = f"{name} {side}"
            if error:
                print(f"{label:28}  {error}")
                failed |= side != "old translator"
                continue
            runs = 1 if side == "Java" and o.no_java else o.runs
            one, peak, printed = measure(command, amount, runs)
            two, more, twice = measure(command, 2 * amount, runs)
            if expected is None:
                expected = (printed, twice)
            note = ""
            if (printed, twice) != expected and side == "central" and alike(name):
                note = "  its output means the same"
            elif (printed, twice) != expected:
                print(f"{label:28}  prints something else than Java: {str(printed)[:200]}")
                failed = True
                continue
            binary = "-"
            if side != "Java":
                stripped = work / "stripped"
                need(["strip", "-o", stripped, command[0]])
                binary = f"{stripped.stat().st_size / 1024:.0f} KB"
            print(f"{label:28}{one:7.2f}s{two - one:7.2f}s{peak / 1024:7.1f} MB{more / 1024:7.1f} MB"
                  f"{binary:>10}{size:8}{note}", flush=True)
    sys.exit(failed)


main()
