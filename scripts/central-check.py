#!/usr/bin/env python3
"""Translates programs through the central layer, builds and runs them, and compares with Java, or
with Python for the programs that are written in it.

    scripts/central-check.py                          # the programs of targets/
    scripts/central-check.py features programs        # those of corpus/features and corpus/programs
    scripts/central-check.py features/Anon*           # some of them
    scripts/central-check.py ShapesAbstract           # one of targets/ by its name
    scripts/central-check.py projects whole-projects  # programs of many files: a directory with the
                                                      # name of the main class in `main`, its sources
                                                      # in `src` and `lib`, in `optional` what only
                                                      # Java gets, and in `jars` the libraries that
                                                      # it needs, as Maven names them; it runs there
    scripts/central-check.py python                   # the Python programs of corpus/python

Prints a line for each program that does not pass, and then the reasons, the most common first.
What Java and Python print is kept in ~/.cache/java-to-rust-checks/central (CENTRAL_CACHE names another
directory), and so is, for half a day, what else depends on nothing but its input: the Core of a
program from one front end, what rustc says of a text, and that a Rust program did as it should.
A program counts as ALIKE, and its first line that differs is shown, if its output means the same
as that of Java or Python: numbers written another way or with another last digit, such as
`10000000.0` for `1.0E7`, another order of what comes out of a hash map or set, or of what is equal in a
priority queue, `["a", true]` for Python's `['a', True]`, and what the JVM itself says of a missing value
or of a cast to the wrong class, where the Rust says the same failure in its own words.
Everything written for a program is in target/central-check/NAME, or SET-NAME where two sets have
a program of that name.
"""
import argparse, collections, concurrent.futures, contextlib, fnmatch, gzip, hashlib, json, os, pathlib, re, shutil, subprocess, sys
import tempfile, threading, time, urllib.request

ROOT = pathlib.Path(__file__).resolve().parent.parent
OUT = ROOT / "target" / "central-check"
CACHE = pathlib.Path(os.environ.get("CENTRAL_CACHE", pathlib.Path.home() / ".cache/java-to-rust-checks/central"))
EXPORTS = [x for p in "api code comp main model tree util".split()
           for x in ("--add-exports", f"jdk.compiler/com.sun.tools.javac.{p}=ALL-UNNAMED")]
SETS = {"targets": ROOT / "targets", "programs": ROOT / "corpus/programs", "features": ROOT / "corpus/features",
        "threads": ROOT / "corpus/threads",
        "whole-program": ROOT / "corpus/whole-program", "projects": ROOT / "corpus/projects",
        "whole-projects": ROOT / "corpus/whole-projects", "porter": ROOT / "corpus/porter",
        "benchmarks": ROOT / "corpus/benchmarks", "python": ROOT / "corpus/python"}
ENDINGS = {"projects": "*/main", "whole-projects": "*/main", "python": "*.py"}


def run(command, **more):
    return subprocess.run([str(c) for c in command], capture_output=True, **more)


# What rustc says of a text, and that a program passed; and Core. Both depend on the tools.
TEXTS = CACHE / f"texts-{hashlib.sha256(run(['rustc', '-vV']).stdout).hexdigest()[:8]}"
CORES = CACHE / f"cores-{hashlib.sha256(run(['javac', '-version']).stdout).hexdigest()[:8]}"


def find(patterns):
    found = []
    for p in patterns or ["targets"]:
        set_, _, name = p.rpartition("/")
        if p in SETS:
            set_, name = p, "*"
        for f in sorted((SETS[set_ or "targets"]).glob(ENDINGS.get(set_, "*.java"))):
            f = f.parent if f.name == "main" else f
            if fnmatch.fnmatch(f.stem, name):
                found.append(f)
    return found


def language(file):
    return "Python" if file.suffix == ".py" else "Java"


def label(file):
    """The name of the program among all of them."""
    same = sum(any((d / (file.stem + e)).exists() for e in ("", ".java", ".py")) for d in SETS.values())
    return f"{file.parent.name}-{file.stem}" if same > 1 else file.stem


def sources(file):
    """The files of the program; `Name.py` can have modules in the directory `name`."""
    if file.suffix == ".py":
        return [file, *sorted(file.with_name(file.stem.lower()).rglob("*.py"))]
    return sorted(file.rglob("*.java")) if file.is_dir() else [file]


def inputs(file):
    """What decides what the original prints: the sources, and what else a program of many files has."""
    return sorted(f for f in file.rglob("*") if f.is_file()) if file.is_dir() else sources(file)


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


def jars(file):
    """The libraries of a program, which are fetched when they are first needed."""
    named = file / "jars"
    out = []
    for group, name, version in (l.split(":") for l in (named.read_text().split() if named.exists() else [])):
        jar = CACHE / "jars" / f"{name}-{version}.jar"
        if not jar.exists():
            jar.parent.mkdir(parents=True, exist_ok=True)
            place = f"{group.replace('.', '/')}/{name}/{version}/{jar.name}"
            with urllib.request.urlopen(f"https://repo1.maven.org/maven2/{place}", timeout=60) as r:
                keep(jar, r.read())
        out.append(jar)
    return out


def class_path(file, work):
    return ":".join(map(str, [work / "classes", file / "resources", *jars(file)]))


def compiled(file, classes, path):
    """The name of the program's main class, whose classes are made; None if javac refuses it."""
    shutil.rmtree(classes, ignore_errors=True)
    classes.mkdir(parents=True)
    if run(["javac", "-nowarn", "-cp", path, "-d", classes, *sources(file)]).returncode:
        return None
    if file.is_dir():
        return file.joinpath("main").read_text().strip()
    package = re.search(r"^package ([\w.]+);", file.read_text(), re.M)
    return (package.group(1) + "." if package else "") + file.stem


def with_rusts_queue(file, work):
    """What Java prints where its priority queue gives equal elements in the order of Rust's."""
    if language(file) != "Java" or not any("PriorityQueue" in f.read_text(errors="replace") for f in sources(file)):
        return None
    queues = work / "queues"
    source = ROOT / "scripts/queues"
    run(["javac", "-nowarn", "--patch-module", f"java.base={source}", "-d", queues, *source.rglob("*.java")])
    path = class_path(file, work)
    main = compiled(file, work / "classes", path)
    command = ["java", "--patch-module", f"java.base={queues}", "-cp", path, main, *arguments(file)]
    try:
        return run(command, stdin=given(file), timeout=30, cwd=home(file)).stdout
    except subprocess.TimeoutExpired:
        return None


BUILT = threading.Lock()


def crates(work):
    """What rustc needs to find the crates that the written program names, which are built once."""
    wanted = re.search(r"^\[dependencies\]\n(.+?)\n\n", (work / "Cargo.toml").read_text(), re.M | re.S)
    if not wanted:
        return []
    made = CACHE / "crates" / digest(wanted.group(1))
    with BUILT:
        if not (made / "src").exists():
            (made / "src").mkdir(parents=True)
            (made / "src/lib.rs").write_text("")
            (made / "Cargo.toml").write_text('[package]\nname = "crates"\nversion = "0.0.0"\nedition = "2024"\n\n'
                                             f"[dependencies]\n{wanted.group(1)}\n\n[workspace]\n")
        r = run(["cargo", "build", "--release", "--quiet", "--message-format=json"], cwd=made, check=True)
    names = [l.split(" ")[0] for l in wanted.group(1).splitlines()]
    # Cargo may keep each crate in a directory of its own.
    out, places = [], set()
    for message in map(json.loads, r.stdout.splitlines()):
        if message["reason"] != "compiler-artifact":
            continue
        files = message["filenames"]
        places |= {pathlib.Path(f).parent for f in files}
        # The package `md-5` makes the crate `md5`.
        if message["package_id"].rpartition("#")[2].partition("@")[0] in names:
            crate = message["target"]["name"]
            out += [x for f in files if f.endswith(".rlib") for x in ("--extern", f"{crate}={f}")]
    out += [x for p in sorted(places) for x in ("-L", f"dependency={p}")]
    return out


def printed(file, work):
    """What Java or Python prints for the program, and its exit code."""
    expected = file.with_suffix(".expected")
    if expected.exists():
        code = file.with_suffix(".exitcode")
        return expected.read_bytes(), int(code.read_text()) if code.exists() else 0
    told = [t for t in (file.with_suffix(".args"), file.with_suffix(".input")) if t.exists()]
    key = CACHE / hashlib.sha256(b"".join(f.read_bytes() for f in (*inputs(file), *told))).hexdigest()[:32]
    if not key.exists():
        command = [sys.executable, file] if language(file) == "Python" else java(file, work)
        if command is None:
            return None
        try:
            r = run([*command, *arguments(file)], stdin=given(file), timeout=30, cwd=home(file))
        except subprocess.TimeoutExpired:
            return None
        CACHE.mkdir(parents=True, exist_ok=True)
        part = key.with_suffix(f".{os.getpid()}")
        part.write_bytes(f"{r.returncode}\n".encode() + r.stdout)
        part.rename(key)
    code, _, out = key.read_bytes().partition(b"\n")
    return out, int(code)


def java(file, work):
    """Compiles the program: the command that runs it."""
    path = class_path(file, work)
    main = compiled(file, work / "classes", path)
    return main and ["java", "-cp", path, main]


def home(file):
    """Where a program runs: one of many files with what it reads."""
    return file if file.is_dir() else None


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


TOKEN = re.compile(r"\d+(?:\.\d+)?(?:[eE][-+]?\d+)?|Infinity|\binf\b|\w+|\S")
HASHED = re.compile(r"Hash(Map|Set)|\b(Map|Set)\.(of|copyOf)|groupingBy|toSet|toMap|toUnmodifiable(Set|Map)|identityHashCode")


# What Python writes, and Rust for the same.
WORDS = {"True": "true", "False": "false", "'": '"'}


def near(a, b, words):
    """Whether two parts of an output mean the same."""
    if a == b or {a, b} == {"Infinity", "inf"} or words.get(a) == b:
        return True
    try:
        x, y = float(a), float(b)
    except ValueError:
        return False
    both = (a + b).lower()
    if "." not in both and "e" not in both:
        return False
    places = [len(t.partition(".")[2]) for t in (a, b)]
    # Halves are rounded another way.
    rounded = "e" not in both and places[0] == places[1] <= 6 and abs(x - y) < 1.01 * 10 ** -places[0]
    # The smallest floats have few digits: 1.4E-45 is 1e-45.
    return rounded or abs(x - y) <= 1e-9 * max(abs(x), abs(y)) or max(abs(x), abs(y)) < 1e-37


# What only the JVM words, and the words for the same failure in Rust.
MISSING, OTHER = "a missing value", "an object of another class"
WORDED = [
    (re.compile(r"Cannot (?:invoke|read|assign|store|load|throw|enter) .*? because .*? is null"), MISSING),
    (re.compile(r"\bName is null\b"), MISSING),
    (re.compile(r"class \S+ cannot be cast to class \S+ \([^()]*\)"), OTHER),
]


def worded(expected, got):
    """Both outputs with the same words for the failures that the JVM words, and all else as it is."""
    got = got.replace("called `Option::unwrap()` on a `None` value", MISSING)
    for says, words in WORDED:
        expected = says.sub(words, expected)
    a, b = expected.split("\n"), got.split("\n")
    if len(a) == len(b):
        # Some missing values have no message in Java.
        a = [y if x.endswith("null") and x[:-4] + MISSING == y else x for x, y in zip(a, b)]
    return "\n".join(a), "\n".join(b)


def alike(expected, got, hashed, words):
    """Whether two outputs mean the same; with `hashed`, in any order. `words`: what is written
    another way."""
    a, b = worded(*(t.decode(errors="replace") for t in (expected, got)))
    if words:
        # A quote inside of quotes.
        a, b = (re.sub(r"""\\(["'])""", r"\1", t) for t in (a, b))
    a, b = ([TOKEN.findall(l) for l in t.splitlines()] for t in (a, b))
    if len(a) == len(b) and all(len(x) == len(y) and all(near(*z, words) for z in zip(x, y)) for x, y in zip(a, b)):
        return True

    def plain(token):
        try:
            return f"{float(token):.9g}"
        except ValueError:
            return words.get(token, token)

    a, b = (sorted(sorted(map(plain, l)) for l in t) for t in (a, b))
    return hashed and a == b


def unordered(file, core):
    """Whether the program has a hash map or set, whose order its language leaves open."""
    if language(file) == "Python":
        return '"set.' in core.read_text() or '"into.set"' in core.read_text()
    return any(HASHED.search(f.read_text(errors="replace")) for f in sources(file))


def check(file, central, again):
    work = OUT / label(file)
    core = OUT / "core" / f"{label(file)}.json"
    if not core.exists():
        return "FRONT", (OUT / "core" / f"{label(file)}.err").read_text()
    shutil.rmtree(work / "src", ignore_errors=True)
    try:
        r = run([central, core, "--strict", "--crate", work], timeout=120, env={**os.environ, "CENTRAL_CHECKED": str(TEXTS)})
    except subprocess.TimeoutExpired:
        return "CENTRAL", "takes longer than two minutes"
    if r.returncode:
        return "CENTRAL", r.stderr.decode(errors="replace")
    expected = printed(file, work)
    # As the program's own Cargo.toml has it.
    checks = re.search(r"overflow-checks = (\w+)", (work / "Cargo.toml").read_text())[1]
    written = sorted((work / "src").glob("*.rs"))
    lines = sum(len(f.read_text().splitlines()) for f in written)
    ours = sum(len(f.read_text().splitlines()) for f in sources(file))
    done = None
    if expected is not None:
        given_ = file.with_suffix(".input")
        more = [expected[0], str(expected[1]), repr(arguments(file)), checks, given_ if given_.exists() else b""]
        done = TEXTS / ("did-" + digest(*(x for f in written for x in (f.name, f)), *more))
        if (before := kept(done)) is not None and not again:
            kind, _, text = before.decode().partition(" ")
            return kind, f"{language(file).lower()} {ours} rust {lines} {text}"
    r = run(["rustc", "--edition", "2024", "-O", "-C", f"overflow-checks={checks}", "-o", work / "bin", *crates(work),
             work / "src/main.rs"])
    if r.returncode:
        return "RUSTC", r.stderr.decode(errors="replace")
    warnings = len(re.findall(rb"^warning: (?!\d+ warnings? emitted|`)", r.stderr, re.M))
    if expected is None:
        return language(file).upper(), f"{language(file)} itself does not finish"
    try:
        r = run([work / "bin", *arguments(file)], stdin=given(file), timeout=30, cwd=home(file))
    except subprocess.TimeoutExpired:
        return "DIFF", "runs longer than 30 seconds"
    (work / "stdout").write_bytes(r.stdout)
    (work / "expected").write_bytes(expected[0])
    (work / "stderr").write_bytes(r.stderr)
    # A program that fails ends with 101 in Rust, unless it asks for a code itself.
    code = 1 if r.returncode == 101 else r.returncode
    kind, note = "PASS", f"warnings {warnings}"
    if r.stdout != expected[0] or code != expected[1]:
        diff = run(["diff", work / "expected", work / "stdout"]).stdout.decode(errors="replace").splitlines()[:6]
        first = (r.stderr.decode(errors="replace").splitlines() or [""])[0]
        hashed = unordered(file, core)
        words = WORDS if language(file) == "Python" else {}
        same = code == expected[1] and alike(expected[0], r.stdout, hashed, words)
        if not same and code == expected[1] and (other := with_rusts_queue(file, work)) is not None:
            same = alike(other, r.stdout, hashed, words)
        if not same:
            return "DIFF", f"exit {r.returncode}, {language(file)} {expected[1]}; {first}\n" + "\n".join(diff)
        shown = [next((l for l in diff if l.startswith(c)), "") for c in "<>"]
        kind, note = "ALIKE", f"{note}  {'  '.join(shown)}"
    keep(done, f"{kind} {note}".encode())
    return kind, f"{language(file).lower()} {ours} rust {lines} {note}"


def lower(files, core, front, versions):
    """The Core of each program, or why there is none, in the directory `core`."""
    keys = {f: CORES / digest(versions[language(f)], label(f), *sources(f)) for f in files}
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
    command = ["java", *EXPORTS, "-cp", front, "JavaFrontend", "--strict", "--library", ROOT / "frontends/java/library"]
    for project in [f for f in files if f.is_dir()]:
        parts = [project / d for d in ("src", "lib") if (project / d).exists()]
        path = ["--classpath", ":".join(map(str, jars(project)))] if jars(project) else []
        r = run([*command, "--main", project.joinpath("main").read_text().strip(), *path, *parts])
        name, text = (f"{label(project)}.err", r.stderr) if r.returncode else (f"{label(project)}.json", r.stdout)
        core.joinpath(name).write_bytes(text)
    commands = {"Java": command, "Python": [sys.executable, "-B", ROOT / "frontends/python/python_frontend.py"]}
    # It names what it writes after the file alone, so each set gets a directory of its own.
    single = collections.defaultdict(list)
    for f in files:
        if not f.is_dir():
            single[f.parent, language(f)].append(f)
    for (_, name), part in single.items():
        with tempfile.TemporaryDirectory(dir=core) as made:
            run([*commands[name], "--batch", made, *part])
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
    parser.add_argument("--central", type=pathlib.Path, help="the command to check, instead of building it")
    parser.add_argument("--report", type=pathlib.Path, help="write the kind of each result and its reason here, as JSON")
    o = parser.parse_args()
    for d in (TEXTS, CORES):
        d.mkdir(parents=True, exist_ok=True)
        for f in d.iterdir():
            # Another check may take the file away in the meantime.
            with contextlib.suppress(FileNotFoundError):
                if time.time() - f.stat().st_mtime > 12 * 3600:
                    f.unlink()
    files = find(o.programs)
    central = o.central or ROOT / "target/debug/central"
    if not o.central:
        made = run(["cargo", "build", "-q", "-p", "central"], cwd=ROOT)
        if made.returncode:
            sys.exit(made.stderr.decode())
    front = OUT / "front-end"
    front.mkdir(parents=True, exist_ok=True)
    versions = {"Java": digest(*sorted((ROOT / "frontends/java").rglob("*.java"))),
                "Python": digest(sys.version, *sorted((ROOT / "frontends/python").glob("*.py")))}
    compiled = front / "version"
    if not compiled.exists() or compiled.read_text() != versions["Java"]:
        made = run(["javac", *EXPORTS, "-nowarn", "-d", front, *sorted((ROOT / "frontends/java").glob("*.java"))])
        if made.returncode:
            sys.exit(made.stderr.decode())
        compiled.write_text(versions["Java"])
    core = OUT / "core"
    core.mkdir(exist_ok=True)
    for f in files:
        core.joinpath(f"{label(f)}.json").unlink(missing_ok=True)
        core.joinpath(f"{label(f)}.err").unlink(missing_ok=True)
    workers = min(o.j, len(files)) or 1
    with concurrent.futures.ThreadPoolExecutor(workers) as pool:
        list(pool.map(lambda part: lower(part, core, front, versions), [files[i::workers] for i in range(workers)]))
        results = list(zip(files, pool.map(lambda f: check(f, central, o.again), files)))
    if o.report:
        o.report.write_text(json.dumps({f.stem: [kind, "" if kind == "PASS" else reason(text)]
                                        for f, (kind, text) in results}))
    reasons = collections.defaultdict(list)
    counts = collections.Counter()
    for f, (kind, text) in results:
        counts[kind] += 1
        if kind in ("PASS", "ALIKE"):
            if o.v or kind == "ALIKE":
                print(f"{label(f)}: {'' if kind == 'PASS' else 'ALIKE '}{text[:240]}")
            continue
        reasons[(kind, reason(text))].append(label(f))
        shown = [l for l in text.splitlines() if l.strip()][: o.l]
        print(f"{label(f)}: {kind} " + "\n    ".join(l[:200] for l in shown))
    if len(files) > 10 and reasons:
        print("\nreasons:")
        for (kind, text), names in sorted(reasons.items(), key=lambda x: -len(x[1]))[:60]:
            print(f"{len(names):4} {kind} {text[:150]}  ({', '.join(names[:3])})")
    good = counts["PASS"] + counts["ALIKE"]
    print(f"\n{good} of {len(files)} pass  {dict(counts)}")
    sys.exit(good != len(files))


main()
