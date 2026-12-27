#!/usr/bin/env python3
"""Compares how fast ports are with how fast Java is, once both are warm.

    tools/ports/speed.py [NAME...] [--work DIR] [--seconds N]

For ports that tools/ports/port.py has made in DIR and that print the same as Java; without names, all of
them. Each program runs again and again in one process for N seconds, in Rust and in Java, and a line
says how long one run takes: the first, and the median of the later half. The last columns are about the
shape of the Rust: how many kinds of objects lie in lists that the whole program shares, how many of its
functions are handed all of these, and how many copies (`.clone()`) it has for 1,000 lines."""
import argparse, os, pathlib, re, shutil, statistics, subprocess, sys

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
AGAIN = """import java.io.*;
public class Again {
    public static void main(String[] given) throws Throwable {
        long end = System.nanoTime() + Long.parseLong(given[0]) * 1000000000L;
        var main = Class.forName(given[1]).getMethod("main", String[].class);
        String[] args = java.util.Arrays.copyOfRange(given, 2, given.length);
        PrintStream out = System.out;
        byte[] in = "3 4 5\\n".getBytes();
        do {
            System.setIn(new ByteArrayInputStream(in));
            System.setOut(new PrintStream(new BufferedOutputStream(OutputStream.nullOutputStream())));
            long start = System.nanoTime();
            main.invoke(null, (Object) args.clone());
            System.err.println("took " + (System.nanoTime() - start));
        } while (System.nanoTime() < end);
    }
}
"""


def times(command, cwd):
    env = {k: v for k, v in os.environ.items() if k not in ("JAVA_TOOL_OPTIONS", "_JAVA_OPTIONS")}
    done = subprocess.run(list(map(str, command)), cwd=cwd, env=env, stdin=subprocess.DEVNULL,
                          stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, timeout=600)
    took = [int(n) / 1e6 for n in re.findall(r"^took (\d+)$", done.stderr.decode(errors="replace"), re.M)]
    if not took:
        raise RuntimeError(done.stderr.decode(errors="replace").strip()[-300:])
    return took[0], statistics.median(took[len(took) // 2:])


def shape(crate):
    text = "".join(p.read_text() for p in (crate / "src").rglob("*.rs"))
    shared = max((len(re.findall(r"^    (?:pub )?\w+: Vec<[A-Z]\w*>", body, re.M))
                  for body in re.findall(r"^(?:pub )?struct \w+ \{\n(.*?)^\}", text, re.M | re.S)), default=0)
    functions = re.findall(r"\bfn \w+[^;{]*\{", text)
    handed = sum("world: &" in f for f in functions)
    return shared, handed, len(functions), 1000 * text.count(".clone()") / max(1, text.count("\n"))


def speed(work, name, seconds):
    import port
    at, crate = work / name, work / name / "crate"
    main = port.MAIN.get(name, "app.Main")
    given = {"fight": [at / "tables", "7500"], "lox": [port.HERE / "lox/test.lox"]}.get(name, [])
    timed = work / "timed" / name
    shutil.rmtree(timed, ignore_errors=True)
    shutil.copytree(crate, timed)
    text = (timed / "src/main.rs").read_text()
    text, n = re.subn(r"^(?:pub )?fn main\(\)", "fn once()", text, flags=re.M)
    if n != 1:
        raise RuntimeError("no plain main function")
    text += f"""
fn main() {{
    let end = std::time::Instant::now() + std::time::Duration::from_secs({seconds});
    loop {{
        let start = std::time::Instant::now();
        once();
        eprintln!("took {{}}", start.elapsed().as_nanos());
        if std::time::Instant::now() >= end {{
            break;
        }}
    }}
}}
"""
    (timed / "src/main.rs").write_text(text)
    env = os.environ | {"CARGO_TARGET_DIR": str(work / "timed/build")}
    built = subprocess.run(["cargo", "build", "-q", "--release"], cwd=timed, env=env, capture_output=True, text=True)
    if built.returncode:
        raise RuntimeError(built.stderr.strip()[-300:])
    crate_name = re.search(r'^name = "(.*)"', (timed / "Cargo.toml").read_text(), re.M)[1]
    binary = timed / "timed-main"
    shutil.copy(work / "timed/build/release" / crate_name, binary)
    rust = times([binary, *given], at)

    again = work / "timed/java"
    if not (again / "Again.class").exists():
        again.mkdir(parents=True, exist_ok=True)
        (again / "Again.java").write_text(AGAIN)
        subprocess.run(["javac", "-d", again, again / "Again.java"], check=True, capture_output=True)
    roots = [port.HERE / name] + [port.sources(work, s) for s in port.PROJECTS[name]]
    jars = [work / "jars" / f"{s.replace(':', '-')}.jar" for s in port.JARS.get(name, [])]
    path = port.joined([again, at / "classes", *jars, *roots, *(r.with_name("resources") for r in roots)])
    java = times(["java", "-cp", path, "Again", seconds, main, *given], at)
    return java, rust, shape(crate)


def run():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("names", nargs="*")
    parser.add_argument("--work", type=pathlib.Path, default=pathlib.Path(__file__).resolve().parents[2] / "target/ports")
    parser.add_argument("--seconds", type=int, default=5)
    args = parser.parse_args()
    work = args.work.resolve()
    same = [p.parent.name for p in sorted(work.glob("*/printed")) if p.read_text() == (p.parent / "expected").read_text()]
    print(f"{'':12}{'Java first':>11}{'later':>9}{'Rust first':>12}{'later':>9}{'faster':>8}   lists  handed all  clones")
    for name in args.names or same:
        try:
            java, rust, (lists, handed, functions, clones) = speed(work, name, args.seconds)
        except (RuntimeError, subprocess.TimeoutExpired) as error:
            print(f"{name:12}{error}")
            continue
        print(f"{name:12}{java[0]:9.2f}ms{java[1]:7.2f}ms{rust[0]:10.2f}ms{rust[1]:7.2f}ms{java[1] / rust[1]:7.2f}x"
              f"{lists:8}{handed:6} of {functions:<5}{clones:5.1f}", flush=True)


if __name__ == "__main__":
    run()
