import com.sun.tools.javac.code.Symbol.ClassSymbol;
import com.sun.tools.javac.code.Flags;
import com.sun.tools.javac.tree.JCTree;
import com.sun.tools.javac.tree.JCTree.*;
import java.io.File;
import java.io.IOException;
import java.io.UncheckedIOException;
import java.nio.file.*;
import java.util.*;
import java.util.regex.Matcher;
import java.util.regex.Pattern;
import java.util.stream.*;

/**
 * Library classes that the front end has in Java of our own, in the directory {@code library}:
 * {@code library/java/util/StringJoiner.java} is the class {@code library.java.util.StringJoiner}.
 * A program that names {@code java.util.StringJoiner} is compiled against that class instead, which
 * is then translated like its own: only what the program uses, in the form that fits it. This is
 * for classes that no other method of the library takes or gives, but for the summaries of numbers:
 * what gives one is a call of theirs. An abstract class here stands for
 * the library's only where a class of the program extends it.
 *
 * <p>The classes of {@code java.io} are the exception: most programs read lines and whole files, for
 * which there are operations. Those that write to a {@code Writer}, or read single characters, get
 * the classes here, unless javac finds that another method of the library takes or gives one.
 */
final class Library {
    static final String PREFIX = "library.";
    /** Stands beside iterators of the program's own. Nothing names it either. */
    private static final String WALK = "java.util.ListWalk";
    private static final Pattern ITERATES = Pattern.compile("(implements\\s[^{]*|new\\s+(java\\.util\\.)?)\\bIterator\\s*<"
            // One that is given back or handed on.
            + "|\\bIterator\\s*<[^;(){}=]*>\\s+(?!iterator\\s*\\()\\w+\\s*[(,)]");
    /** What stands for lists and sets beside things of the program's own that one can go over. Nothing names them either. */
    private static final List<String> ELEMENTS = List.of("java.util.ListElements", "java.util.SetElements");
    private static final Pattern GOES_OVER = Pattern.compile("implements\\s[^{]*\\bIterable\\s*<|new\\s+(java\\.lang\\.)?Iterable\\s*<");
    /** What {@code new Object()} makes: an object that is only itself. Nothing else names the class. */
    private static final String PLAIN = "java.lang.Object";

    /** The files, by the name of the class they stand for. */
    private final Map<String, Path> files = new TreeMap<>();
    /** Single methods of classes that are the library's. */
    final Methods methods = new Methods();
    private final Path plain;
    private final Path walk;
    private final List<Path> elements;
    private final Pattern names;
    /** Whether the program starts threads. */
    static boolean threads;
    /** Whether it asks a lock who has it. */
    static boolean asksLocks;
    private static final Pattern ASKS = Pattern.compile("\\b(isLocked|isHeldBy\\w+|getHoldCount|hasQueued\\w+|getQueueLength)\\b");
    /** What starts them: numbers that these share are the machine's own. */
    private static final Pattern THREADS = Pattern.compile(
            "\\b(new\\s+Thread|extends\\s+Thread|Executors|ExecutorService|ForkJoinPool|CompletableFuture)\\b");
    private static final Set<String> NUMBERS = Set.of("AtomicInteger", "AtomicLong", "AtomicBoolean");
    /** The summaries of numbers. */
    private static final List<String> SUMMARIES = List.of("IntSummaryStatistics", "LongSummaryStatistics", "DoubleSummaryStatistics");
    /** What most programs name, but few extend. */
    private static final Set<String> EXTENDED = Set.of("ArrayList", "HashMap", "HashSet", "LinkedHashSet");
    private static final Pattern EXTENDS = Pattern.compile("\\bextends\\s+(?:java\\.util\\.)?(" + String.join("|", EXTENDED) + ")\\b");
    /** What a program calls that a method of a class here does: that class. */
    private static final Map<String, Pattern> CALLED = Map.of(
            "Texts", Pattern.compile("\\.(stripIndent|translateEscapes)\\(\\)"),
            "Gathering", Pattern.compile("\\bCollector\\.(<[^>()]*>)?of\\(|\\bimplements\\s[^{]*\\bCollector\\s*<"),
            "FileInputStream", Pattern.compile("\\bFiles\\.newInputStream\\("),
            "FileReader", Pattern.compile("\\bFiles\\.newBufferedReader\\("));
    private static final Pattern CHARACTERISTIC = Pattern.compile("(.*\\.)?(IDENTITY_FINISH|UNORDERED|CONCURRENT)");
    /** What makes a summary of numbers without naming its class. */
    private static final Pattern SUMMARY = Pattern.compile("\\bsummar(yStatistics|izing(Int|Long|Double))\\s*\\(");
    private static final Set<String> COLLECTOR = Set.of("Collector", "java.util.stream.Collector");
    /** The classes of the program that collect what a stream has. */
    private final Set<String> collectors = new HashSet<>();
    /** Whether the program can have the classes of {@code java.io} here. */
    boolean streams = true;
    /** Which of them it has. */
    private final Set<String> flowing = new HashSet<>();
    private static final String IO = "java.io.";
    private static final Set<String> SOURCES = Set.of("Reader", "StringReader", "BufferedReader", "InputStream", "ByteArrayInputStream",
            "InputStreamReader", "BufferedInputStream", "FileInputStream", "FileReader");
    private static final Pattern READS = Pattern.compile("\\bDataInputStream\\b|\\.read\\(|\\.readAllBytes\\(\\)|extends (Reader|InputStream)\\b");
    private static final Pattern IMPORT = Pattern.compile("^import library\\.([\\w.]+);", Pattern.MULTILINE);

    /** The class that stands for the library's collections of the class beside the program's own things to go over. */
    static String elements(ClassSymbol c) {
        return PREFIX + "java.util." + JavaOps.type(c.getQualifiedName().toString()) + "Elements";
    }

    Library(Path directory) {
        if (directory != null) {
            try (Stream<Path> walk = Files.walk(directory)) {
                walk.filter(p -> p.toString().endsWith(".java")).forEach(p -> {
                    String name = directory.relativize(p).toString().replace(".java", "").replace(File.separatorChar, '.');
                    if (Methods.has(name)) {
                        methods.add(name, p);
                    } else {
                        files.put(name, p);
                    }
                });
            } catch (IOException e) {
                throw new UncheckedIOException(e);
            }
        }
        plain = files.remove(PLAIN);
        walk = files.remove(WALK);
        elements = ELEMENTS.stream().map(files::remove).filter(Objects::nonNull).toList();
        names = Pattern.compile("\\b(" + files.keySet().stream().map(Library::simple).collect(Collectors.joining("|")) + ")\\b");
    }

    /** The library's own name of a class that stands for one of its. */
    static String original(String name) {
        return name.startsWith(PREFIX) ? name.substring(PREFIX.length()) : name;
    }

    /** Whether the program has one of the classes of {@code java.io} here, or a buffer. */
    boolean flows() {
        return flowing.stream().anyMatch(Library::isFlowing);
    }

    /** Whether it is one of the classes that methods of the library take and give, too. */
    private static boolean isFlowing(String name) {
        return name.startsWith(IO) || name.startsWith("java.nio.");
    }

    private static String simple(String name) {
        return name.substring(name.lastIndexOf('.') + 1);
    }

    private static String outer(String name) {
        return name.substring(0, name.lastIndexOf('.'));
    }

    /** The files that the program needs: those whose class its text names, and those that these name. */
    List<File> needed(List<File> program) throws IOException {
        threads = false;
        asksLocks = false;
        for (File f : program) {
            String text = Files.readString(f.toPath());
            threads |= THREADS.matcher(text).find();
            asksLocks |= ASKS.matcher(text).find();
        }
        if (files.isEmpty()) {
            return List.of();
        }
        Set<String> found = new HashSet<>();
        for (File f : program) {
            String text = Files.readString(f.toPath());
            Stream.of(names, EXTENDS).forEach(p -> p.matcher(text).results().map(m -> m.group(1))
                    .filter(name -> p == EXTENDS || !EXTENDED.contains(name)).forEach(found::add));
            if (SUMMARY.matcher(text).find()) {
                found.addAll(SUMMARIES);
            }
            CALLED.forEach((name, calls) -> {
                if (calls.matcher(text).find()) {
                    found.add(name);
                }
            });
        }
        if (threads) {
            found.removeAll(NUMBERS);
        }
        flowing.clear();
        // Settings are read from what is read sign by sign.
        boolean reads = found.contains("Properties");
        for (File f : program) {
            reads |= READS.matcher(Files.readString(f.toPath())).find();
        }
        Set<Path> needed = new LinkedHashSet<>();
        Deque<Path> work = new ArrayDeque<>();
        for (var e : files.entrySet()) {
            String name = simple(e.getKey());
            if (found.contains(name) && (!isFlowing(e.getKey()) || streams && (reads || !SOURCES.contains(name)))) {
                work.add(e.getValue());
                flowing.add(e.getKey());
            }
        }
        for (File f : program) {
            String text = Files.readString(f.toPath());
            if (plain != null && text.contains("new Object()")) {
                needed.add(plain);
            }
            if (walk != null && ITERATES.matcher(text).find()) {
                needed.add(walk);
            }
            if (walk != null && GOES_OVER.matcher(text).find()) {
                needed.add(walk);
                needed.addAll(elements);
            }
        }
        while (!work.isEmpty()) {
            Path file = work.pop();
            if (needed.add(file)) {
                Matcher m = IMPORT.matcher(Files.readString(file));
                while (m.find()) {
                    work.add(files.get(m.group(1)));
                }
                // The classes of the same package need no import.
                files.forEach((name, other) -> {
                    boolean shared = NUMBERS.contains(simple(name)) && !found.contains(simple(name));
                    if (other.getParent().equals(file.getParent()) && !needed.contains(other) && !shared) {
                        work.add(other);
                    }
                });
            }
        }
        List<File> all = new ArrayList<>(needed.stream().map(Path::toFile).toList());
        List<String> texts = new ArrayList<>();
        for (File f : program) {
            texts.add(Files.readString(f.toPath()));
        }
        all.addAll(methods.needed(texts));
        return all;
    }

    /** Makes the program's files name the classes here instead of the library's. */
    void use(Collection<JCCompilationUnit> units) {
        if (files.isEmpty()) {
            return;
        }
        Set<String> here = new HashSet<>();
        Set<String> bases = new HashSet<>();
        Set<String> declared = new HashSet<>();
        for (JCCompilationUnit unit : units) {
            String own = unit.getPackageName() == null ? "" : unit.getPackageName().toString();
            for (JCTree def : unit.defs) {
                if (def instanceof JCClassDecl c) {
                    declared.add(own + "." + c.name);
                    String name = original(own + "." + c.name);
                    if (own.startsWith(PREFIX) && name.startsWith(IO)) {
                        // Those that only others here name are not the program's.
                        here.addAll(flowing.contains(name) ? List.of(name) : List.of());
                    } else if (own.startsWith(PREFIX)) {
                        ((c.mods.flags & Flags.ABSTRACT) != 0 && name.startsWith("java.util.") ? bases : here).add(name);
                    }
                }
            }
        }
        collectors.clear();
        if (here.contains("java.util.stream.Gathering")) {
            for (JCCompilationUnit unit : units) {
                new com.sun.tools.javac.tree.TreeScanner() {
                    @Override
                    public void visitClassDef(JCClassDecl c) {
                        if (c.implementing.stream().anyMatch(i -> COLLECTOR.contains(raw(i)))) {
                            collectors.add(c.name.toString());
                        }
                        super.visitClassDef(c);
                    }
                }.scan((JCTree) unit);
            }
        }
        for (JCCompilationUnit unit : units) {
            String own = unit.getPackageName() == null ? "" : unit.getPackageName().toString();
            if (!own.startsWith(PREFIX)) {
                use(unit, own, here, bases, declared);
            }
        }
    }

    /** The name of the class in the type, without what it is made for. */
    private static String raw(JCTree type) {
        return (type instanceof JCTypeApply a ? a.clazz : type).toString();
    }

    private void use(JCCompilationUnit unit, String own, Set<String> here, Set<String> bases, Set<String> declared) {
        var tree = JavaFrontend.maker;
        Set<String> packages = new HashSet<>(Set.of("java.lang"));
        Set<String> imported = new HashSet<>();
        Set<String> names = new HashSet<>();
        for (JCTree def : unit.defs) {
            if (def instanceof JCImport i) {
                String name = i.getQualifiedIdentifier().toString();
                if (name.endsWith(".*")) {
                    packages.add(name.substring(0, name.length() - 2));
                } else if (!i.isStatic()) {
                    imported.add(simple(name));
                    names.add(name);
                }
            }
        }
        boolean objects = here.contains(PLAIN);
        Set<String> named = new HashSet<>();
        new com.sun.tools.javac.tree.TreeTranslator() {
            /** The superclass that the name means, where one here stands for it. */
            JCExpression base(JCExpression type) {
                if (type instanceof JCTypeApply a) {
                    a.clazz = base(a.clazz);
                    return a;
                }
                String name = type.toString();
                for (String b : bases) {
                    boolean seen = imported.contains(simple(b)) ? names.contains(b) : packages.contains(outer(b));
                    if (name.equals(b) || name.equals(simple(b)) && seen && !declared.contains(own + "." + name)) {
                        return qualified(tree, PREFIX + b, type.pos);
                    }
                }
                return type;
            }

            @Override
            public void visitClassDef(JCClassDecl c) {
                if (c.extending != null) {
                    c.extending = base(c.extending);
                }
                if (collectors.contains(c.name.toString())) {
                    // What it says of itself is for streams that several threads go through.
                    c.defs = com.sun.tools.javac.util.List.from(c.defs.stream()
                            .filter(d -> !(d instanceof JCMethodDecl m && m.name.contentEquals("characteristics") && m.params.isEmpty())).toList());
                    for (JCExpression i : c.implementing) {
                        if (i instanceof JCTypeApply a && COLLECTOR.contains(raw(i))) {
                            a.clazz = qualified(tree, PREFIX + "java.util.stream.OwnCollector", a.pos);
                        }
                    }
                }
                super.visitClassDef(c);
            }

            @Override
            public void visitSelect(JCFieldAccess s) {
                if (standard(s.selected) != null) {
                    // `System.out.println`: what the program prints needs no object.
                    result = s;
                    return;
                }
                String stream = flows() ? standard(s) : null;
                if (stream != null) {
                    result = qualified(tree, PREFIX + IO + stream, s.pos);
                    return;
                }
                super.visitSelect(s);
                if (here.contains(s.toString()) && !s.toString().equals(PLAIN)) {
                    // `java.util.StringJoiner`, whole: the package goes under `library`.
                    result = qualified(tree, PREFIX + s, s.pos);
                }
            }

            /** `numbers.summaryStatistics()` and `Collectors.summarizingInt(f)`, by the summaries here. */
            @Override
            public void visitApply(JCMethodInvocation m) {
                super.visitApply(m);
                String name = m.meth instanceof JCFieldAccess of ? of.name.toString() : m.meth instanceof JCIdent id ? id.name.toString() : "";
                if (m.meth instanceof JCFieldAccess of && m.args.isEmpty() && here.contains("java.lang.Texts")
                        && (name.equals("stripIndent") || name.equals("translateEscapes"))) {
                    result = apply(m.pos, qualified(tree, PREFIX + "java.lang.Texts." + name, m.pos), of.selected);
                    return;
                }
                if (m.meth instanceof JCFieldAccess of && here.contains("java.util.stream.Gathering") && name.equals("of")
                        && Set.of("Collector", "java.util.stream.Collector").contains(of.selected.toString())
                        && (m.args.size() < 3 || m.args.get(2) instanceof JCFunctionalExpression || m.args.get(2) instanceof JCIdent)) {
                    of.selected = qualified(tree, PREFIX + "java.util.stream.Gathering", m.pos);
                    of.name = JavaFrontend.table.fromString("gathered");
                    // Nobody collects in several places at once, so that nothing is joined.
                    JCExpression joined = m.args.size() > 2 ? m.args.get(2) : null;
                    m.args = com.sun.tools.javac.util.List.from(m.args.stream().filter(a -> a != joined && !CHARACTERISTIC.matcher(a.toString()).matches()).toList());
                    return;
                }
                if (m.meth instanceof JCFieldAccess of && name.equals("printStackTrace") && m.args.size() == 1 && flows()) {
                    // Where in the program it was made is not known.
                    result = apply(m.pos, tree.at(m.pos).Select(m.args.head, JavaFrontend.table.fromString("println")), of.selected);
                    return;
                }
                if (m.meth instanceof JCFieldAccess of && Set.of("Files", "java.nio.file.Files").contains(of.selected.toString())
                        && !m.args.isEmpty() && here.contains("java.io.FileInputStream") && name.equals("newInputStream")) {
                    result = make(m.pos, "FileInputStream", apply(m.pos, tree.at(m.pos).Select(m.args.head, JavaFrontend.table.fromString("toFile"))));
                    return;
                }
                if (m.meth instanceof JCFieldAccess of && Set.of("Files", "java.nio.file.Files").contains(of.selected.toString())
                        && m.args.size() == 1 && here.contains("java.io.FileReader") && name.equals("newBufferedReader")) {
                    result = make(m.pos, "BufferedReader",
                            make(m.pos, "FileReader", apply(m.pos, tree.at(m.pos).Select(m.args.head, JavaFrontend.table.fromString("toFile")))));
                    return;
                }
                if (name.equals("getResourceAsStream") && m.args.size() == 1 && here.contains("java.io.InputStream")) {
                    result = apply(m.pos, qualified(tree, PREFIX + IO + "Resource.open", m.pos), m);
                    return;
                }
                if (!here.contains("java.util.Summaries")) {
                    return;
                }
                if (name.equals("summaryStatistics") && m.args.isEmpty() && m.meth instanceof JCFieldAccess of) {
                    JCExpression all = apply(m.pos, tree.at(m.pos).Select(of.selected, JavaFrontend.table.fromString("toArray")));
                    result = apply(m.pos, qualified(tree, PREFIX + "java.util.Summaries.summaryOf", m.pos), all);
                }
                if (name.startsWith("summarizing") && m.args.size() == 1) {
                    // `collectingAndThen(toList(), all -> Summaries.intSummary(all, f))`
                    String text = unit.toString();
                    String free = Stream.iterate("all", n -> n + "Of").filter(n -> !text.contains(n)).findFirst().get();
                    var all = JavaFrontend.table.fromString(free);
                    String of = name.substring("summarizing".length()).toLowerCase() + "Summary";
                    JCExpression made = apply(m.pos, qualified(tree, PREFIX + "java.util.Summaries." + of, m.pos), tree.at(m.pos).Ident(all), m.args.head);
                    JCVariableDecl param = tree.at(m.pos).VarDef(tree.Modifiers(Flags.PARAMETER), all, null, null);
                    String collectors = "java.util.stream.Collectors.";
                    result = apply(m.pos, qualified(tree, collectors + "collectingAndThen", m.pos),
                            apply(m.pos, qualified(tree, collectors + "toList", m.pos)),
                            tree.at(m.pos).Lambda(com.sun.tools.javac.util.List.of(param), made));
                }
            }

            private JCExpression make(int pos, String stream, JCExpression from) {
                return tree.at(pos).NewClass(null, com.sun.tools.javac.util.List.nil(), qualified(tree, PREFIX + IO + stream, pos),
                        com.sun.tools.javac.util.List.of(from), null);
            }

            private JCExpression apply(int pos, JCExpression f, JCExpression... args) {
                return tree.at(pos).Apply(com.sun.tools.javac.util.List.nil(), f, com.sun.tools.javac.util.List.from(args));
            }

            @Override
            public void visitNewClass(JCNewClass n) {
                if (n.def != null) {
                    n.clazz = base(n.clazz);
                }
                super.visitNewClass(n);
                if (objects && n.def == null && n.args.isEmpty() && n.clazz.toString().equals("Object")) {
                    n.clazz = qualified(tree, PREFIX + PLAIN, n.clazz.pos);
                }
                if (n.def == null && collectors.contains(raw(n.clazz))) {
                    result = apply(n.pos, qualified(tree, PREFIX + "java.util.stream.Gathering.gathered", n.pos), n);
                }
            }

            @Override
            public void visitIdent(JCIdent id) {
                named.add(id.name.toString());
                super.visitIdent(id);
                if (!collectors.isEmpty() && id.name.contentEquals("Characteristics") && !imported.contains("Characteristics")
                        && !declared.contains(own + ".Characteristics")) {
                    // A class that implements `Collector` has the name from there.
                    result = qualified(tree, "java.util.stream.Collector.Characteristics", id.pos);
                }
            }
        }.translate((JCTree) unit);
        com.sun.tools.javac.util.ListBuffer<JCTree> more = new com.sun.tools.javac.util.ListBuffer<>();
        for (String name : here) {
            String simple = simple(name);
            if (!name.equals(PLAIN) && named.contains(simple) && !imported.contains(simple) && !declared.contains(own + "." + simple)
                    && packages.contains(outer(name))) {
                more.add(tree.at(unit.pos).Import((JCFieldAccess) qualified(tree, PREFIX + name, unit.pos), false));
            }
        }
        if (!more.isEmpty()) {
            com.sun.tools.javac.util.List<JCTree> defs = unit.defs;
            int at = defs.head instanceof JCPackageDecl ? 1 : 0;
            unit.defs = at == 1 ? defs.tail.prependList(more.toList()).prepend(defs.head) : defs.prependList(more.toList());
        }
    }

    /** What stands for one of the three streams that every program has. */
    private static String standard(JCExpression e) {
        return switch (e.toString()) {
            case "System.out" -> "PrintStream.OUT";
            case "System.err" -> "PrintStream.ERR";
            case "System.in" -> "StandardInput.IN";
            default -> null;
        };
    }

    static JCExpression qualified(com.sun.tools.javac.tree.TreeMaker tree, String name, int pos) {
        JCExpression out = null;
        for (String part : name.split("\\.")) {
            var n = JavaFrontend.table.fromString(part);
            out = out == null ? tree.at(pos).Ident(n) : tree.at(pos).Select(out, n);
        }
        return out;
    }
}
