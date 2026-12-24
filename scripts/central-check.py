#!/usr/bin/env python3
"""Translates Java programs through the central layer, builds and runs them, and compares with Java.

    scripts/central-check.py                          # the programs of targets/
    scripts/central-check.py features programs        # those of corpus/features and corpus/programs
    scripts/central-check.py features/Anon*           # some of them
    scripts/central-check.py ShapesAbstract           # one of targets/ by its name
    scripts/central-check.py projects                 # programs of many files: a directory with the
                                                      # name of the main class in `main`, its sources
                                                      # in `src` and `lib`, and in `optional` what
                                                      # only Java gets

Prints a line for each program that does not pass, and then the reasons, the most common first.
What Java prints is kept in ~/.cache/java-to-rust-checks/central (CENTRAL_CACHE names another
directory). Everything written for a program is in target/central-check/NAME.
"""
import argparse, collections, concurrent.futures, fnmatch, hashlib, os, pathlib, re, shutil, subprocess, sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
OUT = ROOT / "target" / "central-check"
CACHE = pathlib.Path(os.environ.get("CENTRAL_CACHE", pathlib.Path.home() / ".cache/java-to-rust-checks/central"))
EXPORTS = [x for p in "api code comp main model tree util".split()
           for x in ("--add-exports", f"jdk.compiler/com.sun.tools.javac.{p}=ALL-UNNAMED")]
SETS = {"targets": ROOT / "targets", "programs": ROOT / "corpus/programs", "features": ROOT / "corpus/features",
        "whole-program": ROOT / "corpus/whole-program", "projects": ROOT / "corpus/projects",
        "benchmarks": ROOT / "corpus/benchmarks"}


def run(command, **more):
    return subprocess.run([str(c) for c in command], capture_output=True, **more)


def find(patterns):
    found = []
    for p in patterns or ["targets"]:
        set_, _, name = p.rpartition("/")
        if p in SETS:
            set_, name = p, "*"
        for f in sorted((SETS[set_ or "targets"]).glob("*/main" if set_ == "projects" else "*.java")):
            f = f.parent if f.name == "main" else f
            if fnmatch.fnmatch(f.stem, name):
                found.append(f)
    return found


def sources(file):
    return sorted(file.rglob("*.java")) if file.is_dir() else [file]


def java(file, work):
    """What Java prints for the program, and its exit code."""
    expected = file.with_suffix(".expected")
    if expected.exists():
        code = file.with_suffix(".exitcode")
        return expected.read_bytes(), int(code.read_text()) if code.exists() else 0
    key = CACHE / hashlib.sha256(b"".join(f.read_bytes() for f in sources(file))).hexdigest()[:32]
    if not key.exists():
        classes = work / "classes"
        shutil.rmtree(classes, ignore_errors=True)
        classes.mkdir(parents=True)
        made = run(["javac", "-nowarn", "-d", classes, *sources(file)])
        if made.returncode:
            return None
        if file.is_dir():
            main = file.joinpath("main").read_text().strip()
        else:
            package = re.search(r"^package ([\w.]+);", file.read_text(), re.M)
            main = (package.group(1) + "." if package else "") + file.stem
        try:
            r = run(["java", "-cp", classes, main, *arguments(file)], stdin=given(file), timeout=30)
        except subprocess.TimeoutExpired:
            return None
        CACHE.mkdir(parents=True, exist_ok=True)
        part = key.with_suffix(f".{os.getpid()}")
        part.write_bytes(f"{r.returncode}\n".encode() + r.stdout)
        part.rename(key)
    code, _, out = key.read_bytes().partition(b"\n")
    return out, int(code)


def arguments(file):
    args = file.with_suffix(".args")
    return args.read_text().split() if args.exists() else []


def given(file):
    text = file.with_suffix(".input")
    return open(text) if text.exists() else subprocess.DEVNULL


def reason(text):
    """The first thing that stands in the way, without where it is."""
    lines = [l for l in text.splitlines() if l.strip() and not l.startswith(("Picked up", "rustc refuses", "thread '"))]
    errors = [l for l in lines if l.startswith("error")]
    line = (errors or lines or ["nothing said"])[0]
    return re.sub(r"^(line \d+|\S+\.java:\d+(:\d+)?): ", "", line)


def check(file, central):
    work = OUT / file.stem
    core = OUT / "core" / f"{file.stem}.json"
    if not core.exists():
        return "FRONT", (OUT / "core" / f"{file.stem}.err").read_text()
    shutil.rmtree(work / "src", ignore_errors=True)
    try:
        r = run([central, core, "--crate", work], timeout=120)
    except subprocess.TimeoutExpired:
        return "CENTRAL", "takes longer than two minutes"
    if r.returncode:
        return "CENTRAL", r.stderr.decode(errors="replace")
    r = run(["rustc", "--edition", "2024", "-O", "-C", "overflow-checks=off", "-o", work / "bin", work / "src/main.rs"])
    if r.returncode:
        return "RUSTC", r.stderr.decode(errors="replace")
    warnings = len(re.findall(rb"^warning: (?!\d+ warnings? emitted|`)", r.stderr, re.M))
    expected = java(file, work)
    if expected is None:
        return "JAVA", "Java itself does not finish"
    try:
        r = run([work / "bin", *arguments(file)], stdin=given(file), timeout=30)
    except subprocess.TimeoutExpired:
        return "DIFF", "runs longer than 30 seconds"
    (work / "stdout").write_bytes(r.stdout)
    (work / "expected").write_bytes(expected[0])
    (work / "stderr").write_bytes(r.stderr)
    if r.stdout != expected[0] or r.returncode != expected[1]:
        diff = run(["diff", work / "expected", work / "stdout"]).stdout.decode(errors="replace").splitlines()[:6]
        first = (r.stderr.decode(errors="replace").splitlines() or [""])[0]
        return "DIFF", f"exit {r.returncode}, Java {expected[1]}; {first}\n" + "\n".join(diff)
    lines = sum(len(f.read_text().splitlines()) for f in (work / "src").glob("*.rs"))
    ours = sum(len(f.read_text().splitlines()) for f in sources(file))
    return "PASS", f"java {ours} rust {lines} warnings {warnings}"


def lower(files, core, front):
    """The Core of each program, or why there is none, in the directory `core`."""
    command = ["java", *EXPORTS, "-cp", front, "JavaFrontend", "--library", ROOT / "frontends/java/library"]
    for project in [f for f in files if f.is_dir()]:
        parts = [project / d for d in ("src", "lib") if (project / d).exists()]
        r = run([*command, "--main", project.joinpath("main").read_text().strip(), *parts])
        name, text = (f"{project.name}.err", r.stderr) if r.returncode else (f"{project.name}.json", r.stdout)
        core.joinpath(name).write_bytes(text)
    single = [f for f in files if not f.is_dir()]
    if single:
        run([*command, "--batch", core, *single])


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("programs", nargs="*")
    parser.add_argument("-j", type=int, default=os.cpu_count())
    parser.add_argument("-v", action="store_true", help="also list the programs that pass")
    parser.add_argument("-l", type=int, default=3, help="lines to show of each failure")
    o = parser.parse_args()
    files = find(o.programs)
    made = run(["cargo", "build", "-q", "-p", "central"], cwd=ROOT)
    if made.returncode:
        sys.exit(made.stderr.decode())
    front = OUT / "front-end"
    front.mkdir(parents=True, exist_ok=True)
    made = run(["javac", *EXPORTS, "-nowarn", "-d", front, *sorted((ROOT / "frontends/java").glob("*.java"))])
    if made.returncode:
        sys.exit(made.stderr.decode())
    core = OUT / "core"
    core.mkdir(exist_ok=True)
    for f in files:
        core.joinpath(f"{f.stem}.json").unlink(missing_ok=True)
        core.joinpath(f"{f.stem}.err").unlink(missing_ok=True)
    workers = min(o.j, len(files)) or 1
    with concurrent.futures.ThreadPoolExecutor(workers) as pool:
        list(pool.map(lambda part: lower(part, core, front), [files[i::workers] for i in range(workers)]))
        results = list(zip(files, pool.map(lambda f: check(f, ROOT / "target/debug/central"), files)))
    reasons = collections.defaultdict(list)
    counts = collections.Counter()
    for f, (kind, text) in results:
        counts[kind] += 1
        if kind == "PASS":
            if o.v:
                print(f"{f.stem}: {text}")
            continue
        reasons[(kind, reason(text))].append(f.stem)
        shown = [l for l in text.splitlines() if l.strip()][: o.l]
        print(f"{f.stem}: {kind} " + "\n    ".join(l[:200] for l in shown))
    if len(files) > 10 and reasons:
        print("\nreasons:")
        for (kind, text), names in sorted(reasons.items(), key=lambda x: -len(x[1]))[:60]:
            print(f"{len(names):4} {kind} {text[:150]}  ({', '.join(names[:3])})")
    print(f"\n{counts['PASS']} of {len(files)} pass  {dict(counts)}")
    sys.exit(counts["PASS"] != len(files))


main()
