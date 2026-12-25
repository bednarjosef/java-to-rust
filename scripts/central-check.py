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
A program whose output is Java's to the letter has the result PASS. ALIKE is one with the same words
and numbers but for what the translation leaves open: the last digits and the form of decimal
numbers, and the order of what comes out of a hash map or a hash set.
What Java prints is kept in ~/.cache/java-to-rust-checks/central (CENTRAL_CACHE names another
directory), and so is, for half a day, what else depends on nothing but its input: the Core of a
program from one front end, what rustc says of a text, and that a Rust program did as Java does.
Everything written for a program is in target/central-check/NAME, or SET-NAME where two sets have
a program of that name.
"""
import argparse, collections, concurrent.futures, fnmatch, gzip, hashlib, math, os, pathlib, re, shutil, subprocess, sys
import tempfile, threading, time

ROOT = pathlib.Path(__file__).resolve().parent.parent
OUT = ROOT / "target" / "central-check"
CACHE = pathlib.Path(os.environ.get("CENTRAL_CACHE", pathlib.Path.home() / ".cache/java-to-rust-checks/central"))
EXPORTS = [x for p in "api code comp main model tree util".split()
           for x in ("--add-exports", f"jdk.compiler/com.sun.tools.javac.{p}=ALL-UNNAMED")]
SETS = {"targets": ROOT / "targets", "programs": ROOT / "corpus/programs", "features": ROOT / "corpus/features",
        "whole-program": ROOT / "corpus/whole-program", "projects": ROOT / "corpus/projects",
        "benchmarks": ROOT / "corpus/benchmarks"}


# What gives a Java program something in an order that Java does not promise.
UNORDERED = re.compile(rb"\b(?:Concurrent)?Hash(?:Map|Set)\b|\b(?:Map|Set)\.(?:of|copyOf|ofEntries)\b|"
                       rb"\b(?:groupingBy|partitioningBy|toSet|toMap)\b")
WORD = re.compile(rb"\d+(?:\.\d+)?(?:[eE][-+]?\d+)?|\w+|[^\w\s]")


def alike(given, wanted, unordered):
    """Whether two outputs are the same but for the last digits of decimal numbers and, where the
    program has something unordered, the order of what is printed."""
    if given.count(b"\n") != wanted.count(b"\n"):
        return False

    def words(text):
        found = [(None, float(w), w) if w[:1].isdigit() else (w, 0.0, w) for w in WORD.findall(text)]
        return sorted(found, key=lambda w: (w[0] or b"", w[1])) if unordered else found

    def same(a, b):
        decimal = any(c in a[2] + b[2] for c in b".eE")
        return a[2] == b[2] or a[0] is b[0] is None and decimal and math.isclose(a[1], b[1], rel_tol=1e-9)

    a, b = words(given), words(wanted)
    return len(a) == len(b) and all(map(same, a, b))


def run(command, **more):
    return subprocess.run([str(c) for c in command], capture_output=True, **more)


# What rustc says of a text, and that a program passed; and Core. Both depend on the tools.
TEXTS = CACHE / f"texts-{hashlib.sha256(run(['rustc', '-vV']).stdout).hexdigest()[:8]}"
CORES = CACHE / "cores"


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


def label(file):
    """The name of the program among all of them."""
    same = sum((d / file.name).exists() for d in SETS.values())
    return f"{file.parent.name}-{file.stem}" if same > 1 else file.stem


def sources(file):
    return sorted(file.rglob("*.java")) if file.is_dir() else [file]


def digest(*parts):
    h = hashlib.sha256()
    for p in parts:
        p = p if isinstance(p, bytes) else p.encode() if isinstance(p, str) else p.read_bytes()
        h.update(len(p).to_bytes(8, "big") + p)
    return h.hexdigest()[:32]


def keep(key, content):
    part = key.with_suffix(f".{os.getpid()}-{threading.get_ident()}")
    part.write_bytes(content)
    part.rename(key)


def kept(key):
    if key.exists():
        os.utime(key)
        return key.read_bytes()
    return None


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


def check(file, central, again):
    work = OUT / label(file)
    core = OUT / "core" / f"{label(file)}.json"
    if not core.exists():
        return "FRONT", (OUT / "core" / f"{label(file)}.err").read_text()
    shutil.rmtree(work / "src", ignore_errors=True)
    try:
        r = run([central, core, "--crate", work], timeout=120, env={**os.environ, "CENTRAL_CHECKED": str(TEXTS)})
    except subprocess.TimeoutExpired:
        return "CENTRAL", "takes longer than two minutes"
    if r.returncode:
        return "CENTRAL", r.stderr.decode(errors="replace")
    expected = java(file, work)
    written = sorted((work / "src").glob("*.rs"))
    lines = sum(len(f.read_text().splitlines()) for f in written)
    ours = sum(len(f.read_text().splitlines()) for f in sources(file))
    done = None
    if expected is not None:
        given_ = file.with_suffix(".input")
        inputs = [expected[0], str(expected[1]), repr(arguments(file)), given_ if given_.exists() else b""]
        done = TEXTS / ("ran-" + digest(*(x for f in written for x in (f.name, f)), *inputs))
        if (before := kept(done)) is not None and not again:
            warnings, *other = before.decode().split()
            return "ALIKE" if other else "PASS", f"java {ours} rust {lines} warnings {warnings}"
    r = run(["rustc", "--edition", "2024", "-O", "-C", "overflow-checks=off", "-o", work / "bin", work / "src/main.rs"])
    if r.returncode:
        return "RUSTC", r.stderr.decode(errors="replace")
    warnings = len(re.findall(rb"^warning: (?!\d+ warnings? emitted|`)", r.stderr, re.M))
    if expected is None:
        return "JAVA", "Java itself does not finish"
    try:
        r = run([work / "bin", *arguments(file)], stdin=given(file), timeout=30)
    except subprocess.TimeoutExpired:
        return "DIFF", "runs longer than 30 seconds"
    (work / "stdout").write_bytes(r.stdout)
    (work / "expected").write_bytes(expected[0])
    (work / "stderr").write_bytes(r.stderr)
    exact = r.stdout == expected[0]
    unordered = any(UNORDERED.search(f.read_bytes()) for f in sources(file))
    if r.returncode != expected[1] or not exact and not alike(r.stdout, expected[0], unordered):
        diff = run(["diff", work / "expected", work / "stdout"]).stdout.decode(errors="replace").splitlines()[:6]
        first = (r.stderr.decode(errors="replace").splitlines() or [""])[0]
        return "DIFF", f"exit {r.returncode}, Java {expected[1]}; {first}\n" + "\n".join(diff)
    keep(done, str(warnings).encode() + (b"" if exact else b" alike"))
    return "PASS" if exact else "ALIKE", f"java {ours} rust {lines} warnings {warnings}"


def lower(files, core, front, version):
    """The Core of each program, or why there is none, in the directory `core`."""
    keys = {f: CORES / digest(version, label(f), *sources(f)) for f in files}
    left = []
    for f, key in keys.items():
        if (before := kept(key)) is None:
            left.append(f)
        else:
            ending, text = gzip.decompress(before).split(b"\n", 1)
            core.joinpath(label(f) + ending.decode()).write_bytes(text)
    lower_new(left, core, front)
    for f in left:
        for ending in (".json", ".err"):
            text = core / (label(f) + ending)
            if text.exists():
                keep(keys[f], gzip.compress(ending.encode() + b"\n" + text.read_bytes(), 1))
                break


def lower_new(files, core, front):
    command = ["java", *EXPORTS, "-cp", front, "JavaFrontend", "--library", ROOT / "frontends/java/library"]
    for project in [f for f in files if f.is_dir()]:
        parts = [project / d for d in ("src", "lib") if (project / d).exists()]
        r = run([*command, "--main", project.joinpath("main").read_text().strip(), *parts])
        name, text = (f"{label(project)}.err", r.stderr) if r.returncode else (f"{label(project)}.json", r.stdout)
        core.joinpath(name).write_bytes(text)
    # It names what it writes after the file alone, so each set gets a directory of its own.
    single = collections.defaultdict(list)
    for f in files:
        if not f.is_dir():
            single[f.parent].append(f)
    for part in single.values():
        with tempfile.TemporaryDirectory(dir=core) as made:
            run([*command, "--batch", made, *part])
            for f in part:
                for ending in (".json", ".err"):
                    if (text := pathlib.Path(made) / (f.stem + ending)).exists():
                        text.rename(core / (label(f) + ending))


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("programs", nargs="*")
    parser.add_argument("-j", type=int, default=os.cpu_count())
    parser.add_argument("-v", action="store_true", help="also list the programs that pass")
    parser.add_argument("-l", type=int, default=3, help="lines to show of each failure")
    parser.add_argument("--again", action="store_true", help="build and run also what passed before as it is")
    o = parser.parse_args()
    for d in (TEXTS, CORES):
        d.mkdir(parents=True, exist_ok=True)
        for f in d.iterdir():
            try:
                if time.time() - f.stat().st_mtime > 12 * 3600:
                    f.unlink()
            except FileNotFoundError:
                pass  # Another check that runs has moved or removed it.
    files = find(o.programs)
    made = run(["cargo", "build", "-q", "-p", "central"], cwd=ROOT)
    if made.returncode:
        sys.exit(made.stderr.decode())
    front = OUT / "front-end"
    front.mkdir(parents=True, exist_ok=True)
    made = run(["javac", *EXPORTS, "-nowarn", "-d", front, *sorted((ROOT / "frontends/java").glob("*.java"))])
    if made.returncode:
        sys.exit(made.stderr.decode())
    version = digest(*sorted((ROOT / "frontends/java").rglob("*.java")))
    core = OUT / "core"
    core.mkdir(exist_ok=True)
    for f in files:
        core.joinpath(f"{label(f)}.json").unlink(missing_ok=True)
        core.joinpath(f"{label(f)}.err").unlink(missing_ok=True)
    workers = min(o.j, len(files)) or 1
    with concurrent.futures.ThreadPoolExecutor(workers) as pool:
        list(pool.map(lambda part: lower(part, core, front, version), [files[i::workers] for i in range(workers)]))
        results = list(zip(files, pool.map(lambda f: check(f, ROOT / "target/debug/central", o.again), files)))
    reasons = collections.defaultdict(list)
    counts = collections.Counter()
    for f, (kind, text) in results:
        counts[kind] += 1
        if kind in ("PASS", "ALIKE"):
            if o.v:
                print(f"{label(f)}: {text}" + " alike" * (kind == "ALIKE"))
            continue
        reasons[(kind, reason(text))].append(label(f))
        shown = [l for l in text.splitlines() if l.strip()][: o.l]
        print(f"{label(f)}: {kind} " + "\n    ".join(l[:200] for l in shown))
    if len(files) > 10 and reasons:
        print("\nreasons:")
        for (kind, text), names in sorted(reasons.items(), key=lambda x: -len(x[1]))[:60]:
            print(f"{len(names):4} {kind} {text[:150]}  ({', '.join(names[:3])})")
    passed = counts["PASS"] + counts["ALIKE"]
    print(f"\n{passed} of {len(files)} pass  {dict(counts)}")
    sys.exit(passed != len(files))


main()
