import com.sun.tools.javac.code.Symbol.ClassSymbol;
import com.sun.tools.javac.code.Flags;
import com.sun.tools.javac.code.Symbol;
import com.sun.tools.javac.code.Type;
import com.sun.tools.javac.code.Types;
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

    /** Where in the program something was: what is asked for by {@code getStackTrace()}. */
    private static final String TRACE = "java.lang.StackTraceElement";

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
            "FileReader", Pattern.compile("\\bFiles\\.newBufferedReader\\("),
            "CharsetDecoder", Pattern.compile("\\.newDecoder\\(\\)"),
            "CharsetEncoder", Pattern.compile("\\.newEncoder\\(\\)"),
            "StackTraceElement", Pattern.compile("\\b(getStackTrace|fillInStackTrace)\\(\\)"));
    /** Classes with methods that give or take what can be of a class here. */
    private static final List<String> SIGNED =
            List.of("java.io.File", "java.nio.file.Files", "java.nio.file.Path", "java.nio.file.Paths");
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

    /** Adds the files, and those that they name. */
    private void reach(Deque<Path> work, Set<Path> needed, Set<String> found) throws IOException {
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
        List<String> texts = new ArrayList<>();
        for (File f : program) {
            texts.add(Files.readString(f.toPath()));
        }
        reach(work, needed, found);
        // What is here calls such methods, too.
        List<File> called = List.of();
        for (int known = -1; known != needed.size() + called.size(); ) {
            known = needed.size() + called.size();
            for (Path file : needed) {
                texts.add(Files.readString(file));
            }
            called = methods.needed(texts);
            for (File file : called) {
                String text = Files.readString(file.toPath());
                texts.add(text);
                IMPORT.matcher(text).results().forEach(m -> work.add(files.get(m.group(1))));
                files.forEach((name, other) -> {
                    if (other.getParent().equals(file.toPath().getParent()) && text.matches("(?s).*\\b" + simple(name) + "\\b.*")) {
                        work.add(other);
                    }
                });
            }
            reach(work, needed, found);
        }
        List<File> all = new ArrayList<>(called);
        needed.forEach(file -> all.add(file.toFile()));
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
        // What the program is given has lines of its own.
        boolean given = units.stream().anyMatch(u -> !(u.getPackageName() + "").startsWith(PREFIX) && u.toString().contains("System.in"));
        for (JCCompilationUnit unit : units) {
            String own = unit.getPackageName() == null ? "" : unit.getPackageName().toString();
            if (!own.startsWith(PREFIX)) {
                Lines lines = new Lines();
                if (!given && here.contains(IO + "BufferedReader")) {
                    lines.scan((JCTree) unit);
                }
                use(unit, own, here, bases, declared, lines.kept);
            }
        }
    }

    /** The name of the class in the type, without what it is made for. */
    private static String raw(JCTree type) {
        return (type instanceof JCTypeApply a ? a.clazz : type).toString();
    }

    /**
     * Has the methods of the library that give or take objects of classes that are here do so with those
     * from here: {@code path.toUri()} gives a {@code library.java.net.URI}. It is for before the
     * program's code gets its types.
     */
    void sign(com.sun.tools.javac.model.JavacElements elements, Types types) {
        var ours = new Type.StructuralTypeMapping<Void>() {
            @Override
            public Type visitClassType(Type.ClassType t, Void none) {
                String name = t.tsym.getQualifiedName().toString();
                ClassSymbol own = files.containsKey(name) ? elements.getTypeElement(PREFIX + name) : null;
                return own == null ? super.visitClassType(t, none) : own.type.getTypeArguments().isEmpty() ? types.erasure(own.type)
                        : new Type.ClassType(own.type.getEnclosingType(), t.getTypeArguments().map(a -> a.map(this)), own);
            }
        };
        for (String name : SIGNED) {
            ClassSymbol c = elements.getTypeElement(name);
            for (Symbol s : c == null ? List.<Symbol>of() : c.getEnclosedElements()) {
                if (s instanceof Symbol.MethodSymbol && s.type instanceof Type.ForAll f) {
                    f.tvars.forEach(v -> ((Type.TypeVar) v).setUpperBound(v.getUpperBound().map(ours)));
                    s.type = new Type.ForAll(f.tvars, f.qtype.map(ours));
                } else if (s instanceof Symbol.MethodSymbol) {
                    s.type = s.type.map(ours);
                }
            }
        }
    }

    private void use(JCCompilationUnit unit, String own, Set<String> here, Set<String> bases, Set<String> declared, Set<JCTree> kept) {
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
        boolean traces = here.contains(TRACE);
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
                if (traces) {
                    c.defs = com.sun.tools.javac.util.List.from(c.defs.stream().filter(d -> !traced(d)).toList());
                }
            }

            /** {@code trace()[0]}: the program needs one. */
            @Override
            public void visitIndexed(JCArrayAccess a) {
                if (traces && a.indexed instanceof JCMethodInvocation m && called(m).equals("getStackTrace")) {
                    result = a;
                    return;
                }
                super.visitIndexed(a);
            }

            @Override
            public void visitExec(JCExpressionStatement s) {
                boolean set = traces && s.expr instanceof JCMethodInvocation m
                        && (called(m).equals("fillInStackTrace") && m.args.isEmpty() || called(m).equals("setStackTrace") && harmless(m.args, Set.of()));
                super.visitExec(s);
                if (set) {
                    result = tree.at(s.pos).Skip();
                }
            }

            @Override
            public void visitSelect(JCFieldAccess s) {
                if (kept.contains(s)) {
                    result = s;
                    return;
                }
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
                if (kept.contains(m)) {
                    return;
                }
                String name = called(m);
                if (traces && name.equals("getStackTrace") && m.args.isEmpty()) {
                    result = apply(m.pos, qualified(tree, PREFIX + TRACE + ".none", m.pos));
                    return;
                }
                if (traces && name.equals("fillInStackTrace") && m.args.isEmpty()) {
                    result = m.meth instanceof JCFieldAccess of && !of.selected.toString().equals("super") ? of.selected
                            : tree.at(m.pos).Ident(JavaFrontend.table.fromString("this"));
                    return;
                }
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
                    result = make(m.pos, IO + "FileInputStream", apply(m.pos, tree.at(m.pos).Select(m.args.head, JavaFrontend.table.fromString("toFile"))));
                    return;
                }
                if (m.meth instanceof JCFieldAccess of && Set.of("Files", "java.nio.file.Files").contains(of.selected.toString())
                        && m.args.size() == 1 && here.contains("java.io.FileReader") && name.equals("newBufferedReader")) {
                    result = make(m.pos, IO + "BufferedReader",
                            make(m.pos, IO + "FileReader", apply(m.pos, tree.at(m.pos).Select(m.args.head, JavaFrontend.table.fromString("toFile")))));
                    return;
                }
                if (m.meth instanceof JCFieldAccess of && m.args.isEmpty() && here.contains("java.nio.charset.CharsetDecoder")
                        && (name.equals("newDecoder") || name.equals("newEncoder"))) {
                    result = make(m.pos, "java.nio.charset.Charset" + name.substring(3), of.selected);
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

            private JCExpression make(int pos, String name, JCExpression from) {
                return tree.at(pos).NewClass(null, com.sun.tools.javac.util.List.nil(), qualified(tree, PREFIX + name, pos),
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
                if (simple("." + n.clazz).equals("Scanner") && !n.args.isEmpty() && n.args.head.toString().equals("System.in")) {
                    // It reads the numbers and lines that the program is given, whoever reads bytes elsewhere.
                    result = n;
                    return;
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
                if (kept.contains(id)) {
                    result = qualified(tree, IO + id.name, id.pos);
                    return;
                }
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

    /**
     * The readers that a method makes itself and asks for lines alone: {@code new BufferedReader(new
     * InputStreamReader(Main.class.getResourceAsStream("words.txt")))}. The operations on the lines of a
     * text do for these, whatever the rest of the program reads character by character.
     */
    private static final class Lines extends com.sun.tools.javac.tree.TreeScanner {
        private static final Set<String> ASKED = Set.of("readLine", "lines", "close");
        /** The names of the classes in such readers, and the calls that open what they read. */
        final Set<JCTree> kept = Collections.newSetFromMap(new IdentityHashMap<>());

        @Override
        public void visitMethodDef(JCMethodDecl m) {
            super.visitMethodDef(m);
            Map<String, JCVariableDecl> locals = new HashMap<>();
            Set<String> twice = new HashSet<>();
            Map<String, Integer> uses = new HashMap<>();
            Map<String, Integer> fine = new HashMap<>();
            Map<String, Integer> read = new HashMap<>();
            m.params.forEach(p -> twice.add(p.name.toString()));
            new com.sun.tools.javac.tree.TreeScanner() {
                private void count(Map<String, Integer> all, JCTree e) {
                    if (e instanceof JCIdent id) {
                        all.merge(id.name.toString(), 1, Integer::sum);
                    }
                }

                @Override
                public void visitVarDef(JCVariableDecl v) {
                    if (locals.put(v.name.toString(), v) != null) {
                        twice.add(v.name.toString());
                    }
                    super.visitVarDef(v);
                }

                @Override
                public void visitIdent(JCIdent id) {
                    count(uses, id);
                }

                @Override
                public void visitApply(JCMethodInvocation call) {
                    if (call.meth instanceof JCFieldAccess of && call.args.isEmpty() && ASKED.contains(of.name.toString())) {
                        count(fine, of.selected);
                    }
                    super.visitApply(call);
                }

                @Override
                public void visitBinary(JCBinary b) {
                    if (b.rhs.toString().equals("null")) {
                        count(fine, b.lhs);
                    }
                    super.visitBinary(b);
                }

                @Override
                public void visitNewClass(JCNewClass n) {
                    if (simple("." + n.clazz).equals("InputStreamReader")) {
                        count(fine, n.args.head);
                        count(read, n.args.head);
                    }
                    super.visitNewClass(n);
                }
            }.scan(m.body);
            for (JCVariableDecl v : locals.values()) {
                String name = v.name.toString();
                if (!is(v, "BufferedReader") || twice.contains(name) || !Objects.equals(uses.get(name), fine.get(name))
                        || !(v.init instanceof JCNewClass whole && makes(whole, "BufferedReader") && whole.args.head instanceof JCNewClass from)) {
                    continue;
                }
                List<JCTree> found = new ArrayList<>(Arrays.asList(v.vartype, whole.clazz, from.clazz));
                if (makes(from, "InputStreamReader")) {
                    JCExpression opened = from.args.head;
                    if (opened instanceof JCIdent id && locals.get(id.name.toString()) instanceof JCVariableDecl in && is(in, "InputStream")
                            && !twice.contains(id.name.toString()) && uses.get(id.name.toString()).equals(fine.get(id.name.toString()))
                            && read.get(id.name.toString()) == 1) {
                        found.add(in.vartype);
                        opened = in.init;
                    }
                    if (opened instanceof JCMethodInvocation call && called(call).equals("getResourceAsStream") && call.args.size() == 1) {
                        found.add(call);
                    } else if (opened instanceof JCNewClass file && makes(file, "FileInputStream")) {
                        found.add(file.clazz);
                    } else {
                        continue;
                    }
                } else if (!makes(from, "FileReader") && !makes(from, "StringReader")) {
                    continue;
                }
                kept.addAll(found);
            }
        }

        private static boolean is(JCVariableDecl v, String type) {
            return v.vartype != null && simple("." + v.vartype).equals(type);
        }

        private static boolean makes(JCNewClass n, String type) {
            return n.def == null && !n.args.isEmpty() && simple("." + n.clazz).equals(type);
        }
    }

    private static String called(JCMethodInvocation m) {
        return m.meth instanceof JCFieldAccess of ? of.name.toString() : m.meth instanceof JCIdent id ? id.name.toString() : "";
    }

    /** A {@code fillInStackTrace()} of the program's own, which does nothing else than that. */
    private static boolean traced(JCTree def) {
        if (!(def instanceof JCMethodDecl m && m.name.contentEquals("fillInStackTrace") && m.params.isEmpty() && m.body != null)) {
            return false;
        }
        Set<String> locals = new HashSet<>();
        new com.sun.tools.javac.tree.TreeScanner() {
            @Override
            public void visitVarDef(JCVariableDecl v) {
                locals.add(v.name.toString());
                super.visitVarDef(v);
            }
        }.scan(m.body);
        return harmless(List.of(m.body), locals);
    }

    /** Whether the code changes only what the locals have, and calls nothing that could do more. */
    private static boolean harmless(List<? extends JCTree> code, Set<String> locals) {
        boolean[] only = {true};
        new com.sun.tools.javac.tree.TreeScanner() {
            private void changes(JCExpression e) {
                only[0] &= e instanceof JCIdent id && locals.contains(id.name.toString());
            }

            @Override
            public void visitAssign(JCAssign a) {
                changes(a.lhs);
                super.visitAssign(a);
            }

            @Override
            public void visitAssignop(JCAssignOp a) {
                changes(a.lhs);
                super.visitAssignop(a);
            }

            @Override
            public void visitUnary(JCUnary u) {
                if (u.getTag().isIncOrDecUnaryOp()) {
                    changes(u.arg);
                }
                super.visitUnary(u);
            }

            @Override
            public void visitApply(JCMethodInvocation m) {
                String name = called(m);
                only[0] &= name.startsWith("get") || name.endsWith("StackTrace") || Set.of("none", "equals", "size", "length", "toArray").contains(name)
                        || m.meth instanceof JCFieldAccess of && of.selected instanceof JCIdent id && locals.contains(id.name.toString());
                super.visitApply(m);
            }
        }.scan(com.sun.tools.javac.util.List.from(code));
        return only[0];
    }

    /** Whether the class is one of the library's. */
    static boolean has(JCClassDecl c) {
        return c.sym.getQualifiedName().toString().startsWith(PREFIX);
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
