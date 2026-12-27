#!/usr/bin/env python3
"""Ports real projects with the porter and compares what they print with Java.

    tools/ports/port.py [NAME...] [--central COMMAND] [--work DIR] [-- OPTIONS OF CENTRAL]

Without names, all of them. `algorithms` are all programs of TheAlgorithms/Java, `algorithms/NAME`
is one of them. Each directory beside this script has a small program of ours that uses
the project; the sources of the project itself are fetched into the work directory (`target/ports`),
from Maven's repository or from git at the revision below. The port is DIR/NAME/crate, and what the
porter said is in DIR/NAME/log. A line for each says how long the port took, how many lines and
`todo!`s it has, and whether it prints the same as Java."""
import argparse, os, pathlib, subprocess, sys, time, urllib.error, urllib.request, zipfile

HERE = pathlib.Path(__file__).resolve().parent
ROOT = HERE.parent.parent
MAVEN = "https://repo1.maven.org/maven2"
JSPECIFY = "org.jspecify:jspecify:1.0.0"
LANG = ("https://github.com/apache/commons-lang", "9f8fbc028f3d", "src/main/java")
IO = ("https://github.com/apache/commons-io", "ad45beb22d04", "src/main/java")
CSV = ("https://github.com/apache/commons-csv", "67bc619ae41e", "src/main/java")
CHESS = ("https://github.com/bhlangonijr/chesslib", "12dac82e0726", "src/main/java")
RE2J = ("https://github.com/google/re2j", "23434d1c2305", "java")
JSOUP = ("https://github.com/jhy/jsoup", "d90d57521d93", "src/main/java")
LOX = ("https://github.com/munificent/craftinginterpreters", "71981404a0e2", "java")
JSON = ("https://github.com/ralfstx/minimal-json", "c091e6985620", "com.eclipsesource.json/src/main/java")
CRFORGE = ("https://github.com/voonhous/crforge", "5bcfbf134988", "core/src/main/java")
ALGORITHMS = ("https://github.com/TheAlgorithms/Java", "c01edae7b36b", "src/main/java")
TDIGEST = "com.tdunning:t-digest:3.3"

# What each program is built from: sources of Maven's (group:name:version) or of git's (URL, revision,
# directory). The main class is app.Main unless MAIN says otherwise.
PROJECTS = {
    "brotli": ["org.brotli:dec:0.1.2"],
    "chess": [CHESS, LANG],
    "cli": ["commons-cli:commons-cli:1.9.0"],
    "codec": ["commons-codec:commons-codec:1.17.1"],
    "commonmark": ["org.commonmark:commonmark:0.24.0", JSPECIFY],
    "csv": [CSV, IO, LANG],
    "diff": ["io.github.java-diff-utils:java-diff-utils:4.15", JSPECIFY],
    "digest": [TDIGEST],
    "eval": ["com.fathzer:javaluator:3.0.6"],
    "exp4j": ["net.objecthunter:exp4j:0.4.8"],
    "fight": [CRFORGE],
    "io": [IO],
    "jama": ["gov.nist.math:jama:1.0.3"],
    "jbox2d": ["org.jbox2d:jbox2d-library:2.2.1.1"],
    "json": [JSON],
    "jsoup": [JSOUP, JSPECIFY],
    "jzlib": ["com.jcraft:jzlib:1.1.3"],
    "lang": [LANG],
    "lang-text": [LANG],
    "lox": [LOX],
    "luaj": ["org.luaj:luaj-jse:3.0.1"],
    "mustache": ["com.samskivert:jmustache:1.16"],
    "poly": ["org.orbisgis:poly2tri-core:0.1.2"],
    "qr": ["io.nayuki:qrcodegen:1.8.0"],
    "re2j": [RE2J, JSPECIFY],
    "sql": ["com.github.vertical-blank:sql-formatter:2.0.5"],
    "tdigest": [TDIGEST],
    "xz": ["org.tukaani:xz:1.10"],
    "yaml": ["org.snakeyaml:snakeyaml-engine:2.9"],
    "zxing": ["com.google.zxing:core:3.5.3"],
}
MAIN = {"chess": "Main", "csv": "CsvDemo", "fight": "slice.Main", "json": "Main", "jsoup": "Main",
        "lox": "com.craftinginterpreters.lox.Lox"}
# Libraries that are only on the class path, and annotation processors.
JARS = {"fight": ["com.fasterxml.jackson.core:jackson-annotations:2.23",
                  "com.fasterxml.jackson.core:jackson-core:2.23.0",
                  "com.fasterxml.jackson.core:jackson-databind:2.23.0", "io.airlift:aircompressor:2.0.3"]}
PROCESSORS = {"fight": ["org.projectlombok:lombok:1.18.48"]}


def download(what, kind, to):
    group, name, version = what.split(":")
    if not to.exists():
        to.parent.mkdir(parents=True, exist_ok=True)
        url = f"{MAVEN}/{group.replace('.', '/')}/{name}/{version}/{name}-{version}{kind}.jar"
        part = to.with_suffix(".part")
        for wait in (5, 20, 60, None):
            try:
                urllib.request.urlretrieve(url, part)
                break
            except urllib.error.HTTPError as error:
                # Too many requests at once: Maven Central wants them slower.
                if error.code != 429 or wait is None:
                    raise
                time.sleep(wait)
        part.rename(to)
    return to


def sources(work, what):
    if isinstance(what, str):
        name = what.replace(":", "-")
        into = work / "sources" / name
        if not into.exists():
            jar = download(what, "-sources", work / "jars" / f"{name}-sources.jar")
            zipfile.ZipFile(jar).extractall(into)
        return into
    url, revision, inside = what
    into = work / "sources" / url.rsplit("/", 1)[1]
    if not into.exists():
        subprocess.run(["git", "clone", "-q", "--filter=blob:none", "--no-checkout", url, into], check=True)
        subprocess.run(["git", "-C", into, "checkout", "-q", revision], check=True)
    return into / inside


def ran(command, cwd, seconds=600, **env):
    env = {k: v for k, v in os.environ.items() if k not in ("JAVA_TOOL_OPTIONS", "_JAVA_OPTIONS")} | env
    try:
        done = subprocess.run(
            list(map(str, command)), cwd=cwd, env=env, timeout=seconds, capture_output=True, input=b"3 4 5\n"
        )
    except subprocess.TimeoutExpired:
        return 124, "", f"more than {seconds} s"
    return done.returncode, done.stdout.decode(errors="replace"), done.stderr.decode(errors="replace")


def joined(paths):
    return os.pathsep.join(map(str, paths))


def algorithms(work, wanted):
    """The classes with a main method in TheAlgorithms/Java: name -> main class."""
    root = sources(work, ALGORITHMS)
    files = [f for f in sorted(root.rglob("*.java")) if "static void main(" in f.read_text()]
    mains = {f"algorithms/{f.stem}": ".".join(f.relative_to(root).with_suffix("").parts) for f in files}
    return {n: m for n, m in mains.items() if wanted in ("algorithms", n)}


def port(name, central, work, options, main=None):
    at = work / name
    at.mkdir(parents=True, exist_ok=True)
    roots = [HERE / name] + [sources(work, s) for s in PROJECTS[name]] if not main else [sources(work, ALGORITHMS)]
    main = main or MAIN.get(name, "app.Main")
    libraries, processors = (
        [download(s, "", work / "jars" / f"{s.replace(':', '-')}.jar") for s in of.get(name, [])]
        for of in (JARS, PROCESSORS))
    paths = []
    if libraries or processors:
        paths += ["--classpath", joined(libraries + processors)]
    if processors:
        paths += ["--processorpath", joined(processors)]
    arguments = []
    if name == "fight":
        subprocess.run([sys.executable, HERE / "fight/tables.py", at / "tables"], check=True)
        arguments = [at / "tables", "7500"]
    elif name == "lox":
        arguments = [HERE / "lox/test.lox"]

    start = next(p for r in roots if (p := r / (main.replace(".", "/") + ".java")).exists())
    (at / "classes").mkdir(exist_ok=True)
    javac = ["javac", "-nowarn", "-encoding", "UTF-8", "-d", at / "classes", "-sourcepath", joined(roots)]
    # What a processor adds to a class is only seen in the files that javac is given.
    files = sorted({start, *(f for r in roots for f in r.rglob("*.java"))}) if processors else [start]
    ours = {"--classpath": "--class-path", "--processorpath": "--processor-path"}
    code, _, err = ran([*javac, *([ours.get(p, p) for p in paths] or ["-proc:none"]), *files], at)
    if code:
        said = err.strip().splitlines()
        return f"javac fails: {next((line for line in said if 'error: ' in line), said[0])}"
    # Java finds resources beside the sources, as the porter does.
    resources = [r.with_name("resources") for r in roots]
    java = ran(["java", "-cp", joined([at / "classes", *libraries, *roots, *resources]), main, *arguments], at)
    (at / "expected").write_text(java[1])

    began = time.time()
    code, out, err = ran([central, *roots, "--main", main, *paths, "--crate", at / "crate", *options], at, 7200)
    took = time.time() - began
    (at / "log").write_text(out + err)
    if code:
        return f"not ported after {took:.0f} s: see {at / 'log'}"
    text = "".join(p.read_text() for p in (at / "crate/src").rglob("*.rs"))
    said = f"{took:.0f} s, {text.count(chr(10))} lines, {text.count('todo!(')} todo!"
    code, _, err = ran(["cargo", "build", "-q", "--release"], at / "crate", 3600, CARGO_TARGET_DIR=str(work / "build"))
    if code:
        with (at / "log").open("a") as log:
            log.write(err)
        return f"{said}, does not build"
    manifest = (at / "crate/Cargo.toml").read_text().splitlines()
    crate = next(line for line in manifest if line.startswith("name")).split('"')[1]
    rust = ran([work / "build/release" / crate, *arguments], at)
    (at / "printed").write_text(rust[1])
    if rust[:2] == java[:2]:
        return f"{said}, same as Java"
    return f"{said}, DIFFERS (exit codes {java[0]} and {rust[0]})"


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("names", nargs="*")
    parser.add_argument("--central", type=pathlib.Path, default=ROOT / "target/release/central")
    parser.add_argument("--work", type=pathlib.Path, default=ROOT / "target/ports")
    ours, options = sys.argv[1:], []
    if "--" in ours:
        ours, options = ours[: ours.index("--")], ours[ours.index("--") + 1 :]
    args = parser.parse_args(ours)
    central, work = args.central.resolve(), args.work.resolve()
    chosen = {}
    for name in args.names or PROJECTS:
        found = algorithms(work, name) if name.startswith("algorithms") else {name: None} if name in PROJECTS else {}
        if not found:
            parser.error(f"no such project: {name}")
        chosen |= found
    for name, main in chosen.items():
        print(f"{name}: {port(name, central, work, options, main)}", flush=True)


if __name__ == "__main__":
    main()
