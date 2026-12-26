import com.sun.source.tree.*;
import com.sun.source.util.*;
import com.sun.tools.javac.api.JavacTaskImpl;
import com.sun.tools.javac.code.Flags;
import com.sun.tools.javac.code.Symbol;
import com.sun.tools.javac.code.Symbol.*;
import com.sun.tools.javac.code.Type;
import com.sun.tools.javac.code.TypeTag;
import com.sun.tools.javac.code.Types;
import com.sun.tools.javac.tree.JCTree;
import com.sun.tools.javac.tree.JCTree.*;
import com.sun.tools.javac.tree.TreeInfo;
import java.io.*;
import java.nio.charset.StandardCharsets;
import java.nio.file.*;
import java.util.*;
import java.util.stream.*;
import javax.lang.model.element.ElementKind;
import javax.tools.*;

/**
 * The Java front end: reads Java with javac and writes the program in Core, the central layer
 * (docs/central-layer.md), as JSON on standard output.
 *
 * <p>Everything Java leaves implicit is made explicit here and nowhere else: numeric promotion,
 * boxing, captured variables, the outer instance, overload resolution, switch fall-through. A call
 * into the JDK becomes an operation of Core by {@link JavaOps}, never a translation of the JDK's
 * code. What has no counterpart becomes a marker, the operation {@code todo} with a short text and
 * the type of what stood there, and the port goes on around it. With {@code --strict} it is reported
 * with its file and line instead, all of it in one run, and there is no program.
 *
 * <p>Only what {@code main} can reach is lowered ({@link Reachability}), so what the rest of a
 * program or a library uses does no harm, not even a class that is missing.
 *
 * <p>The directory {@code library} has Java of our own for library classes that are neither a type
 * of Core nor operations, such as {@code StringJoiner} ({@link Library}).
 *
 * <p>Usage: {@code java JavaFrontend [--library DIR] [--main CLASS] [--classpath PATH] [--processorpath PATH]
 * [--add-exports MODULE/PACKAGE=ALL-UNNAMED] [--strict] [--survey [--everything]] FILE_OR_DIR...}. With {@code --processorpath} the annotation processors found there
 * run as in the program's own build, and what they generate or add is part of the program.
 * {@code --survey} counts the constructs that stand in the way, the most common first, each with
 * the first place that has it; with {@code --everything}, in every class and not only in what
 * {@code main} can reach.
 */
public class JavaFrontend {
    static Types types;
    static com.sun.tools.javac.code.Symtab symbols;
    static com.sun.tools.javac.model.JavacElements elements;
    static com.sun.tools.javac.tree.TreeMaker maker;
    static com.sun.tools.javac.util.Names table;
    static final Map<String, Problem> problems = new LinkedHashMap<>();
    static Library library = new Library(null);
    static boolean survey;
    /** Whether what has no counterpart stands in the way of the whole program. */
    static boolean strict;
    static boolean everything;
    /** Where the files are that a class can ask for by name. */
    static final Set<Path> roots = new LinkedHashSet<>();
    /** Those that the program names, by the name it has for them. */
    static final Map<String, String> resources = new TreeMap<>();
    /** Whether the program asks for any. */
    static boolean asks;
    /** The whole numbers that the source writes in base 16, and those that it writes in base 10. */
    static final Set<Long> hex = new TreeSet<>();
    static final Set<Long> decimal = new HashSet<>();
    static final Map<JCCompilationUnit, CharSequence> texts = new HashMap<>();
    /** Whether the program asks what a thread is called. */
    static boolean names;
    /** Whether the program reads its standard input. */
    static boolean reads;

    /** Whether the program names a language whose texts are not those of no language in particular. */
    static boolean foreign;

    /** The languages of which that is not so. */
    static final Set<String> PLAIN = Set.of("ROOT", "US", "ENGLISH", "UK", "CANADA");

    /** Notes the file that a text of the program names, if there is one. */
    static void resource(String name) {
        if (name.isBlank() || name.length() > 200 || name.contains("\n") || resources.containsKey(name)) {
            return;
        }
        for (Path root : roots) {
            try {
                Path file = root.resolve(name.startsWith("/") ? name.substring(1) : name);
                if (Files.isRegularFile(file) && !name.endsWith(".java")) {
                    resources.put(name, Files.readString(file));
                    return;
                }
            } catch (IOException | InvalidPathException e) {
                // It is no name, or no text.
            }
        }
    }

    /** What stands in the way: how often, and the first place that has it. */
    static final class Problem {
        int count;
        final String place;

        Problem(String place) {
            this.place = place;
        }
    }

    static void problem(String place, String what) {
        problems.computeIfAbsent(survey ? what : place + ": " + what, k -> new Problem(place)).count++;
    }

    /** What the program leaves out without a marker of its own, each with its place. */
    static final Set<List<String>> open = new LinkedHashSet<>();

    /** The failure of a collection that is changed while it is walked. */
    static final String CHANGED = "java.util.ConcurrentModificationException";

    /** The handlers that wait for it, and whether the program raises it itself. */
    static final Set<String> waiting = new LinkedHashSet<>();
    static boolean raised;

    static void leftOut(String place, String what) {
        if (strict) {
            problem(place, what);
        } else {
            open.add(List.of(place, brief(what)));
        }
    }

    /** What has no counterpart, as short as a person needs it: {@code Thread.start}. */
    static String brief(String what) {
        return what.replaceAll("\\b(?:[a-z][a-z0-9_]*\\.)+(?=[A-Z])", "").replaceAll("/\\d+\\b", "");
    }

    public static void main(String[] args) throws Exception {
        String mainClass = null;
        String classpath = null;
        String processors = null;
        String batch = null;
        List<File> files = new ArrayList<>();
        exports.clear();
        for (int i = 0; i < args.length; i++) {
            switch (args[i]) {
                case "--main" -> mainClass = args[++i];
                case "--classpath" -> classpath = args[++i];
                case "--library" -> library = new Library(Path.of(args[++i]));
                case "--processorpath" -> processors = args[++i];
                case "--add-exports" -> exports.addAll(List.of("--add-exports", args[++i]));
                case "--strict" -> strict = true;
                case "--survey" -> survey = strict = true;
                case "--everything" -> everything = true;
                case "--batch" -> batch = args[++i];
                case "--resources" -> roots.add(Path.of(args[++i]));
                default -> {
                    Path source = Path.of(args[i]);
                    if (Files.isDirectory(source)) {
                        roots.add(source.resolveSibling("resources"));
                        roots.add(source);
                    }
                    try (Stream<Path> walk = Files.walk(Path.of(args[i]))) {
                        walk.filter(p -> p.toString().endsWith(".java") && !p.endsWith("module-info.java")
                                && !p.endsWith("package-info.java")).sorted().forEach(p -> files.add(p.toFile()));
                    }
                }
            }
        }
        if (batch != null) {
            // Each file is a program of its own: `NAME.json`, or `NAME.err` with what stands in the way.
            for (File f : files) {
                String name = f.getName().replace(".java", "");
                StringBuilder errors = new StringBuilder();
                String program = null;
                try {
                    program = lower(List.of(f), null, classpath, null, errors);
                } catch (Throwable t) {
                    errors.append(failure(t));
                }
                Files.writeString(Path.of(batch, name + (program == null ? ".err" : ".json")), program == null ? errors : program);
            }
            return;
        }
        StringBuilder errors = new StringBuilder();
        String program = null;
        try {
            program = lower(files, mainClass, classpath, processors, errors);
        } catch (Throwable t) {
            // The exit code tells a mistake of the front end from one of the program.
            System.err.print(failure(t));
            System.exit(3);
        }
        if (program == null) {
            System.err.print(errors);
            System.exit(1);
        }
        PrintStream out = new PrintStream(new FileOutputStream(FileDescriptor.out), false, StandardCharsets.UTF_8);
        out.print(program);
        out.flush();
    }

    /** The packages of the JDK's modules that the program reaches into. */
    static final List<String> exports = new ArrayList<>();

    static String failure(Throwable t) {
        String places = Arrays.stream(t.getStackTrace())
                .filter(at -> at.getModuleName() == null).limit(6).map(at -> "  at " + at + "\n").collect(Collectors.joining());
        return "the front end fails: " + t + "\n" + places;
    }

    /**
     * The member of a class that an error is in, the class where it is in none, or its file where
     * that does not matter: an import, or an annotation. Null where nothing is known of its place.
     */
    static JCTree member(Collection<JCCompilationUnit> units, Diagnostic<? extends JavaFileObject> d) {
        for (JCCompilationUnit unit : units) {
            if (!unit.sourcefile.equals(d.getSource())) {
                continue;
            }
            JCTree at = unit;
            List<JCTree> defs = unit.defs;
            while (true) {
                JCTree next = null;
                for (JCTree def : defs) {
                    int start = TreeInfo.getStartPos(def);
                    if (start <= d.getPosition() && (next == null || start >= TreeInfo.getStartPos(next))) {
                        next = def;
                    }
                }
                if (next == null || next instanceof JCImport || next instanceof JCPackageDecl) {
                    return at;
                }
                if (inAnnotation(next, d.getPosition())) {
                    return unit;
                }
                at = next;
                if (!(next instanceof JCClassDecl c)) {
                    return at;
                }
                defs = c.defs;
            }
        }
        return null;
    }

    static boolean inAnnotation(JCTree tree, long position) {
        boolean[] found = {false};
        new com.sun.tools.javac.tree.TreeScanner() {
            boolean inside;

            @Override
            public void scan(JCTree t) {
                boolean outer = inside;
                inside |= t instanceof JCAnnotation;
                found[0] |= inside && t != null && (t.pos == position || t.getStartPosition() == position);
                super.scan(t);
                inside = outer;
            }
        }.scan(tree);
        return found[0];
    }

    /** The program that the files make up, or null and why not. */
    static String lower(List<File> files, String mainClass, String classpath, String processors, StringBuilder errors)
            throws Exception {
        problems.clear();
        open.clear();
        waiting.clear();
        raised = false;
        JavaCompiler compiler = ToolProvider.getSystemJavaCompiler();
        DiagnosticCollector<JavaFileObject> diagnostics = new DiagnosticCollector<>();
        StandardJavaFileManager manager = compiler.getStandardFileManager(diagnostics, Locale.ROOT, StandardCharsets.UTF_8);
        List<String> options = new ArrayList<>(List.of("-Xlint:none", "-XDshould-stop.at=FLOW"));
        options.addAll(exports);
        if (processors == null) {
            options.add("-proc:none");
        } else {
            // What the processors write goes into a directory of its own, not among the sources.
            String generated = Files.createTempDirectory("generated").toString();
            options.addAll(List.of("-processorpath", processors, "-s", generated, "-d", generated));
        }
        // Without one, javac would take the classes of this front end for the program's.
        options.addAll(List.of("-classpath", classpath == null ? "no-classes" : classpath));
        List<File> sources = new ArrayList<>(files);
        sources.addAll(library.needed(files));
        JavacTask task = (JavacTask) compiler.getTask(null, manager, diagnostics, options, null,
                manager.getJavaFileObjectsFromFiles(sources));
        types = Types.instance(((JavacTaskImpl) task).getContext());
        symbols = com.sun.tools.javac.code.Symtab.instance(((JavacTaskImpl) task).getContext());
        elements = (com.sun.tools.javac.model.JavacElements) task.getElements();
        maker = com.sun.tools.javac.tree.TreeMaker.instance(((JavacTaskImpl) task).getContext());
        table = com.sun.tools.javac.util.Names.instance(((JavacTaskImpl) task).getContext());
        // The files given, in their order, then those that annotation processors generated.
        Set<JCCompilationUnit> units = new LinkedHashSet<>();
        for (CompilationUnitTree unit : task.parse()) {
            units.add((JCCompilationUnit) unit);
        }
        boolean parsed = diagnostics.getDiagnostics().stream().noneMatch(d -> d.getKind() == Diagnostic.Kind.ERROR);
        library.use(units);
        ListPositions.rewrite(units);
        Filled.rewrite(units);
        Iterators.rewrite(units);
        task.addTaskListener(new TaskListener() {
            @Override
            public void finished(TaskEvent e) {
                if (e.getKind() == TaskEvent.Kind.ANALYZE && e.getCompilationUnit() instanceof JCCompilationUnit unit) {
                    units.add(unit);
                }
            }
        });
        if (parsed) {
            ((JavacTaskImpl) task).enter();
            library.sign(elements, types);
            task.analyze();
            library.methods.use(units);
            Sequences.rewrite(units);
        }
        // What javac says of code that can run stands in the way; the rest of the program may name
        // classes that are not there.
        Map<JCTree, List<String>> broken = new IdentityHashMap<>();
        for (Diagnostic<? extends JavaFileObject> d : diagnostics.getDiagnostics()) {
            if (d.getKind() == Diagnostic.Kind.ERROR) {
                String text = (d.getSource() == null ? "" : d.getSource().getName()) + ":" + d.getLineNumber() + ": error: "
                        + d.getMessage(Locale.ROOT).replace(Library.PREFIX, "");
                JCTree member = parsed && d.getSource() != null ? member(units, d) : null;
                if (member == null) {
                    errors.append(text).append('\n');
                } else {
                    broken.computeIfAbsent(member, k -> new ArrayList<>()).add(text);
                }
            }
        }
        String program = null;
        boolean refused = !errors.isEmpty();
        if (!refused) {
            Lowering lowering = new Lowering(List.copyOf(units), broken);
            program = lowering.program(mainClass);
            refused = lowering.refused();
            if (!problems.isEmpty()) {
                program = null;
                problems.entrySet().stream().sorted(Comparator.comparing(e -> -e.getValue().count)).forEach(e -> errors.append(
                        survey ? e.getValue().count + "\t" + e.getKey() + "\t" + e.getValue().place : e.getKey()).append('\n'));
            }
        }
        if (refused && library.flows() && library.streams) {
            // With the classes of `java.io` here, or without: what leaves less of the program open.
            StringBuilder others = new StringBuilder();
            library.streams = false;
            String other = lower(files, mainClass, classpath, processors, others);
            library.streams = true;
            if (open(other) < open(program)) {
                errors.setLength(0);
                errors.append(others);
                return other;
            }
        }
        return program;
    }

    /** How much of the program is left open. */
    private static long open(String program) {
        return program == null ? Long.MAX_VALUE : java.util.regex.Pattern.compile("\\{\"Op\":\\[\"todo\"").matcher(program).results().count();
    }
}

/** JSON text, built bottom up. */
final class Json {
    static String string(String s) {
        StringBuilder out = new StringBuilder("\"");
        for (int i = 0; i < s.length(); i++) {
            char c = s.charAt(i);
            switch (c) {
                case '"' -> out.append("\\\"");
                case '\\' -> out.append("\\\\");
                default -> {
                    if (c < 0x20 || c > 0x7e) {
                        out.append(String.format("\\u%04x", (int) c));
                    } else {
                        out.append(c);
                    }
                }
            }
        }
        return out.append('"').toString();
    }

    static String list(List<String> items) {
        return "[" + String.join(",", items) + "]";
    }

    static String strings(List<String> items) {
        return list(items.stream().map(Json::string).toList());
    }

    /** {@code {"name": {"key": value, ...}}}. */
    static String node(String name, String... pairs) {
        return "{" + string(name) + ":" + object(pairs) + "}";
    }

    static String object(String... pairs) {
        StringBuilder out = new StringBuilder("{");
        for (int i = 0; i < pairs.length; i += 2) {
            out.append(i == 0 ? "" : ",").append(string(pairs[i])).append(":").append(pairs[i + 1]);
        }
        return out.append("}").toString();
    }

    static String tuple(String name, String... values) {
        return "{" + string(name) + ":" + (values.length == 1 ? values[0] : list(List.of(values))) + "}";
    }
}

/** A class that Core gets: one of the program's, or a library interface or exception it extends. */
final class Lowering {
    final List<JCCompilationUnit> units;
    /** The program's classes, each with the unit it is in. */
    final Map<ClassSymbol, JCClassDecl> classes = new LinkedHashMap<>();
    final Map<ClassSymbol, JCCompilationUnit> unitOf = new HashMap<>();
    /** What an iterator that has no {@code remove} of its own fails with there. */
    private static final String CANNOT = "java.lang.UnsupportedOperationException";
    /** Library interfaces that classes of the program implement, and library exceptions it names. */
    final Set<ClassSymbol> library = new LinkedHashSet<>();
    /** The library's types that Core has nothing for, by name, and how many type variables each has. */
    final Map<String, Integer> absent = new LinkedHashMap<>();
    /** The local variables that a local or anonymous class captures. */
    final Map<ClassSymbol, List<VarSymbol>> captures = new HashMap<>();
    final Map<ClassSymbol, Boolean> outer = new HashMap<>();
    private final Map<MethodSymbol, MethodSymbol> roots = new HashMap<>();
    private Set<MethodSymbol> hiding;
    /** The names of the classes that Core speaks of: the program gets each of them. */
    final Map<ClassSymbol, String> names = new LinkedHashMap<>();
    final Reachability reached;
    final StaticCode statics = new StaticCode(this);
    /** The classes that the program keeps in variables. */
    final ClassValues values = new ClassValues(this);
    /** The class with the program's {@code main}: its static code runs first. */
    ClassSymbol start;

    /** What javac refuses, by the member or class it is in. */
    final Map<JCTree, List<String>> broken;

    Lowering(List<JCCompilationUnit> units, Map<JCTree, List<String>> broken) {
        this.units = units;
        this.broken = broken;
        for (JCCompilationUnit unit : units) {
            // `Integer.TYPE` is `int.class`.
            new com.sun.tools.javac.tree.TreeTranslator() {
                @Override
                public void visitSelect(JCFieldAccess tree) {
                    super.visitSelect(tree);
                    if (tree.name.contentEquals("TYPE") && tree.sym instanceof VarSymbol v
                            && (JavaFrontend.types.unboxedType(v.owner.type).isPrimitive() || v.owner.getQualifiedName().contentEquals("java.lang.Void"))) {
                        Type of = JavaFrontend.types.unboxedType(v.owner.type);
                        JCExpression literal = JavaFrontend.maker.at(tree.pos).ClassLiteral(of.isPrimitive() ? of : JavaFrontend.symbols.voidType);
                        result = literal.setType(tree.type);
                    }
                }
            }.translate(unit);
            new com.sun.tools.javac.tree.TreeScanner() {
                @Override
                public void visitClassDef(JCClassDecl tree) {
                    if (tree.sym != null) {
                        classes.put(tree.sym, tree);
                        unitOf.put(tree.sym, unit);
                    }
                    super.visitClassDef(tree);
                }

                @Override
                public void visitVarDef(JCVariableDecl tree) {
                    if (tree.sym != null && (tree.sym.flags() & Flags.ENUM) == 0) {
                        given(tree.sym.name.toString(), tree.init);
                    }
                    super.visitVarDef(tree);
                }

                @Override
                public void visitAssign(JCAssign tree) {
                    JCTree to = TreeInfo.skipParens(tree.lhs);
                    given(String.valueOf(TreeInfo.name(to instanceof JCArrayAccess a ? a.index : to)), tree.rhs);
                    super.visitAssign(tree);
                }
            }.scan(unit);
        }
        reached = new Reachability(classes, broken.keySet());
        JavaFrontend.reads = false;
        JavaFrontend.foreign = false;
        JavaFrontend.asks = false;
        JavaFrontend.names = false;
        JavaFrontend.resources.clear();
        new com.sun.tools.javac.tree.TreeScanner() {
            @Override
            public void visitSelect(JCFieldAccess s) {
                JavaFrontend.names |= s.name.contentEquals("getName") && s.sym != null
                        && s.sym.owner.getQualifiedName().contentEquals("java.lang.Thread");
                JavaFrontend.reads |= s.sym instanceof VarSymbol && (s.name.contentEquals("in")
                        && s.sym.owner.getQualifiedName().contentEquals("java.lang.System")
                        || s.sym.owner.getQualifiedName().contentEquals(Library.PREFIX + "java.io.StandardInput"));
                JavaFrontend.foreign |= s.sym instanceof VarSymbol && s.sym.owner.getQualifiedName().contentEquals("java.util.Locale")
                        && !JavaFrontend.PLAIN.contains(s.name.toString());
                super.visitSelect(s);
            }
        }.scan(com.sun.tools.javac.util.List.from(classes.values().stream().filter(c -> !Library.has(c)).toList()));
        JavaOps.lines();
    }

    /** The library's interfaces that the classes of the program implement which objects are made of. */
    void implemented() {
        Symbol list = JavaFrontend.elements.getTypeElement(ClassLowering.LIST) instanceof ClassSymbol c ? c : null;
        Symbol collection = JavaFrontend.elements.getTypeElement(ClassLowering.COLLECTION) instanceof ClassSymbol c ? c : null;
        for (ClassSymbol c : reached.created) {
            boolean lists = list != null && c.isSubClass(list, JavaFrontend.types);
            boolean collects = collection != null && c.isSubClass(collection, JavaFrontend.types);
            for (Type s : JavaFrontend.types.closure(c.type)) {
                if (lists && list.isSubClass(s.tsym, JavaFrontend.types) || collects && collection.isSubClass(s.tsym, JavaFrontend.types)) {
                    // The library gets what is in it.
                    continue;
                }
                String name = ((ClassSymbol) s.tsym).getQualifiedName().toString();
                if (JavaOps.USER_IMPLEMENTED.contains(name) && !(c.isAnonymous() && JavaOps.functional(s) != null)) {
                    library.add((ClassSymbol) s.tsym);
                }
            }
        }
    }

    boolean ours(Symbol c) {
        return c instanceof ClassSymbol s && (classes.containsKey(s) || library.contains(s));
    }

    static boolean isException(Type t) {
        for (Type at = t; at != null && at.tsym instanceof ClassSymbol c; at = JavaFrontend.types.supertype(at)) {
            if (c.getQualifiedName().contentEquals("java.lang.Throwable")) {
                return true;
            }
            if (at.hasTag(TypeTag.NONE)) {
                return false;
            }
        }
        return false;
    }

    /** The names of the anonymous classes. */
    private final Map<ClassSymbol, String> shorts = new HashMap<>();

    String name(ClassSymbol c) {
        return names.computeIfAbsent(c, s -> {
            if (s.isAnonymous() || s.owner.kind != com.sun.tools.javac.code.Kinds.Kind.PCK
                    && s.owner.kind != com.sun.tools.javac.code.Kinds.Kind.TYP) {
                return s.flatName().toString();
            }
            return Library.original(s.getQualifiedName().toString());
        });
    }

    String shortName(ClassSymbol c) {
        if (!c.isAnonymous()) {
            return c.getSimpleName().toString();
        }
        String known = shorts.get(c);
        if (known == null) {
            shorts.put(c, known = anonymousName(c));
        }
        return known;
    }

    /** The names of the variables, the fields and the places that classes without a name are made for. */
    private final Map<ClassSymbol, String> madeFor = new HashMap<>();

    private void given(String name, JCExpression value) {
        if (value != null && TreeInfo.skipParens(value) instanceof JCNewClass n && n.def != null && n.def.sym != null) {
            // `operators[INDEX_ADDITION]` is about the addition.
            String[] words = name.replaceFirst("^INDEX_|_INDEX$", "").split("_");
            String told = Arrays.stream(words).filter(w -> !w.isEmpty()).map(w -> name.matches("[A-Z0-9_]+") ? w.toLowerCase() : w)
                    .map(w -> Character.toUpperCase(w.charAt(0)) + w.substring(1)).collect(Collectors.joining());
            if (told.length() > 3) {
                madeFor.put(n.def.sym, told);
            }
        }
    }

    private String anonymousName(ClassSymbol c) {
        // The iterator that a class `Table` gives is a `TableIterator`.
        Type base = c.getInterfaces().isEmpty() ? c.getSuperclass() : c.getInterfaces().head;
        String kind = base.tsym.getSimpleName().toString().replaceFirst("^.*[a-z0-9](?=[A-Z])", "");
        ClassSymbol host = c.owner.enclClass();
        String around = host == null || host == c ? "" : shortName(host);
        String told = madeFor.get(c);
        if (told != null && !kind.endsWith(told)) {
            String name = told.endsWith(kind) ? told : told + kind;
            if (!shorts.containsValue(name) && classes.keySet().stream().noneMatch(k -> k.name.contentEquals(name))) {
                return name;
            }
        }
        String name = around.endsWith(kind) ? around : around + kind;
        // Another one in the same class is told apart by the method that makes it.
        if ((name.equals(around) || shorts.containsValue(name)) && c.owner instanceof MethodSymbol m && !m.isConstructor()
                && !m.name.isEmpty()) {
            String by = m.name.toString().replaceFirst("^(create|make|new|build|get|as|to|of)(?=[A-Z])", "");
            by = Character.toUpperCase(by.charAt(0)) + by.substring(1);
            name = by.endsWith(kind) ? by : by + kind;
        }
        return name;
    }

    /**
     * The name that a method and all it overrides share: the name, the number of parameters, and
     * their types where a class has another method of that shape, of its own or inherited.
     */
    String methodName(MethodSymbol m) {
        MethodSymbol root = root(m);
        String name = root.name + "/" + root.type.getParameterTypes().size();
        if (!ours((ClassSymbol) root.owner) && root != m) {
            // `toArray` takes an array, or what makes one.
            boolean several = StreamSupport.stream(root.owner.members().getSymbolsByName(root.name).spliterator(), false)
                    .filter(s -> s instanceof MethodSymbol o && o.type.getParameterTypes().size() == root.type.getParameterTypes().size()).count() > 1;
            return several ? name + ":" + parameters(root, false) : name;
        }
        if (listed(m) != null) {
            // One that gives a collection of the program stands beside the one that gives one of the library, or the other way round.
            return methodName(root) + "~";
        }
        int same = 0;
        boolean alike = false;
        String shown = parameters(root, false);
        for (Symbol s : ((ClassSymbol) root.owner).members().getSymbolsByName(root.name)) {
            if (s instanceof MethodSymbol o && o.type.getParameterTypes().size() == root.type.getParameterTypes().size()) {
                same++;
                alike |= o != root && parameters(o, false).equals(shown);
            }
        }
        boolean hiding = hiding().contains(root);
        if (same > 1 || hiding) {
            name += ":" + (alike ? parameters(root, true) : shown);
        }
        // Another class's method can have the very same signature.
        return hiding && (root.isStatic() || root.isPrivate()) ? name + "@" + name((ClassSymbol) root.owner) : name;
    }

    /** The collection that a collection of the program is, as a type, or null if it is none. */
    Type collected(Type t) {
        ClassSymbol base = JavaFrontend.elements.getTypeElement(ClassLowering.COLLECTION) instanceof ClassSymbol c ? c : null;
        return base == null || t.tsym == null || !ours(t.tsym) ? null : JavaFrontend.types.asSuper(t, base);
    }

    /** Whether the method {@code own} of the program does what {@code m} of the library says, for a {@code t}. */
    static boolean stands(MethodSymbol own, MethodSymbol m, Type t) {
        return !own.isStatic() && own.params().size() == m.params().size() && JavaFrontend.types.overrideEquivalent(
                JavaFrontend.types.memberType(t, own), JavaFrontend.types.memberType(t, m));
    }

    /** The version of the library's method {@code m} that a collection of the program, a {@code t}, has of its own, or {@code m}. */
    MethodSymbol own(MethodSymbol m, Type t) {
        if (m.isStatic() || ours((ClassSymbol) m.owner) || collected(t) == null) {
            return m;
        }
        for (Type s : JavaFrontend.types.closure(t)) {
            for (Symbol o : ours(s.tsym) ? s.tsym.members().getSymbolsByName(m.name) : List.<Symbol>of()) {
                if (o instanceof MethodSymbol own && stands(own, m, t)) {
                    return own;
                }
            }
        }
        // With none of its own, a collection is only equal to itself.
        return List.of("equals", "hashCode").contains(m.name.toString())
                ? (MethodSymbol) JavaFrontend.symbols.objectType.tsym.members().findFirst(m.name) : m;
    }

    /** Whether a collection of the program is wanted as one of the library's. */
    boolean asCollection(Type from, Type to) {
        return to.tsym != null && !ours(to.tsym) && collected(from) != null
                && List.of("List", "Set", "Deque").contains(String.valueOf(JavaOps.type(to.tsym.getQualifiedName().toString())));
    }

    /** Whether a list of the program's own collections is wanted as one of the library's: `List<Chain<T>>` as `List<Iterable<T>>`. */
    boolean asCollections(Type from, Type to) {
        if (from.tsym == null || to.tsym == null || ours(to.tsym) || from.isPrimitive()
                || !"List".equals(JavaOps.type(to.tsym.getQualifiedName().toString()))
                || collected(from) == null && (ours(from.tsym) || !"List".equals(JavaOps.type(from.tsym.getQualifiedName().toString())))) {
            return false;
        }
        Type own = part(from);
        Type wanted = part(to);
        return own != null && wanted != null && asCollection(own, wanted) && "List".equals(JavaOps.type(wanted.tsym.getQualifiedName().toString()));
    }

    /** What is in a collection of the type, or null. */
    Type part(Type t) {
        Type over = JavaFrontend.types.asSuper(t, JavaFrontend.symbols.iterableType.tsym);
        return over == null || over.getTypeArguments().isEmpty() ? null : JavaFrontend.types.wildUpperBound(over.getTypeArguments().head);
    }

    /** The map that a map of the program is, as a type, or null if it is none. */
    Type mapped(Type t) {
        return t.tsym == null || !ours(t.tsym) ? null : ClassLowering.MAPS.stream().map(JavaFrontend.elements::getTypeElement)
                .filter(ClassSymbol.class::isInstance).map(c -> JavaFrontend.types.asSuper(t, (ClassSymbol) c)).filter(Objects::nonNull)
                .findFirst().orElse(null);
    }

    /** Whether a map of the program is wanted as one of the library's. */
    boolean asMap(Type from, Type to) {
        return to.tsym != null && !ours(to.tsym) && mapped(from) != null
                && "Map".equals(JavaOps.type(to.tsym.getQualifiedName().toString()));
    }

    /** Whether a map of the program, whose type is given, does with its entries what the library's does. */
    boolean plainMap(Type t) {
        for (ClassSymbol c = (ClassSymbol) t.tsym; !ClassLowering.MAPS.contains(c.getQualifiedName().toString()); c = (ClassSymbol) c.getSuperclass().tsym) {
            for (Symbol s : c.members().getSymbols(s -> s instanceof MethodSymbol && !s.isStatic() && !s.isConstructor())) {
                if (root((MethodSymbol) s) != s) {
                    return false;
                }
            }
            boolean[] byUse = {false};
            new com.sun.tools.javac.tree.TreeScanner() {
                @Override
                public void visitApply(JCMethodInvocation call) {
                    // With a third value it keeps the entries in the order of their use.
                    byUse[0] |= call.meth instanceof JCIdent i && i.name.contentEquals("super") && call.args.size() == 3;
                    super.visitApply(call);
                }
            }.scan(classes.get(c));
            if (byUse[0]) {
                return false;
            }
        }
        return true;
    }

    /** What methods give back that they made themselves and that nothing else has. */
    private Set<JCTree> leaving;

    /** Whether the object that the expression has goes to whoever called the method, and is nowhere else. */
    boolean leaves(JCTree e) {
        if (leaving == null) {
            leaving = Collections.newSetFromMap(new IdentityHashMap<>());
            classes.values().stream().flatMap(c -> c.defs.stream()).forEach(d -> {
                if (d instanceof JCMethodDecl m && m.body != null) {
                    leaving(m.body);
                }
            });
        }
        return leaving.contains(e);
    }

    private void leaving(JCBlock body) {
        Set<Symbol> made = new HashSet<>();
        Set<Symbol> others = new HashSet<>();
        List<JCIdent> given = new ArrayList<>();
        new com.sun.tools.javac.tree.TreeScanner() {
            private int inside;

            @Override
            public void visitVarDef(JCVariableDecl v) {
                super.visitVarDef(v);
                if (v.init instanceof JCNewClass) {
                    made.add(v.sym);
                }
            }

            @Override
            public void visitSelect(JCFieldAccess f) {
                if (!(f.selected instanceof JCIdent) || inside > 0) {
                    super.visitSelect(f);
                }
            }

            @Override
            public void visitReturn(JCReturn r) {
                if (r.expr instanceof JCIdent i && inside == 0) {
                    given.add(i);
                } else {
                    super.visitReturn(r);
                }
            }

            @Override
            public void visitIdent(JCIdent i) {
                others.add(i.sym);
            }

            @Override
            public void visitLambda(JCLambda l) {
                inside++;
                super.visitLambda(l);
                inside--;
            }

            @Override
            public void visitClassDef(JCClassDecl c) {
                inside++;
                super.visitClassDef(c);
                inside--;
            }
        }.scan(body);
        given.stream().filter(i -> made.contains(i.sym) && !others.contains(i.sym)).forEach(leaving::add);
    }

    /** The method that {@code m} overrides, where one of them gives a collection of the library and the other one of the program; or null. */
    MethodSymbol listed(MethodSymbol m) {
        if (m.isConstructor() || m.isStatic() || m.getReturnType().isPrimitive() || m.getReturnType().hasTag(TypeTag.VOID)) {
            return null;
        }
        MethodSymbol root = root(m);
        return root != m && ours((ClassSymbol) root.owner) && (asCollection(m.getReturnType(), root.getReturnType())
                || asCollections(m.getReturnType(), root.getReturnType())
                || elements(m.getReturnType(), root.getReturnType()) != null) ? root : null;
    }

    /** The class whose objects are the library's lists, or its sets, as an {@code Iterable} of the program; or null if none is wanted. */
    ClassSymbol elements(Type from, Type to) {
        if (from == null || from.tsym == null || to.tsym == null || !to.tsym.getQualifiedName().contentEquals("java.lang.Iterable") || !ours(to.tsym)
                || !(from.tsym instanceof ClassSymbol) || ours(from.tsym)) {
            return null;
        }
        return JavaFrontend.elements.getTypeElement(Library.elements((ClassSymbol) from.tsym)) instanceof ClassSymbol c
                && classes.containsKey(c) && reached.runs(ClassLowering.member(c, "of")) ? c : null;
    }

    /** The types of the method's parameters, by their simple names unless `whole`. */
    private static String parameters(MethodSymbol m, boolean whole) {
        return m.type.getParameterTypes().stream().map(t -> parameter(JavaFrontend.types.erasure(t), whole))
                .collect(Collectors.joining(","));
    }

    private static String parameter(Type t, boolean whole) {
        if (t instanceof Type.ArrayType a) {
            return parameter(a.elemtype, whole) + "[]";
        }
        return (whole ? t.tsym.getQualifiedName() : t.tsym.getSimpleName()).toString();
    }

    /** The first method that `m` overrides, or `m`. */
    private MethodSymbol root(MethodSymbol m) {
        MethodSymbol known = roots.get(m);
        if (known != null) {
            return known;
        }
        MethodSymbol root = m;
        ClassSymbol owner = (ClassSymbol) m.owner;
        if (!m.isConstructor() && !m.isStatic() && !m.isPrivate()) {
            for (Type t : JavaFrontend.types.closure(owner.type)) {
                if (t.tsym == owner || !(t.tsym instanceof ClassSymbol c)) {
                    continue;
                }
                for (Symbol s : c.members().getSymbolsByName(m.name)) {
                    if (s instanceof MethodSymbol o && !o.isStatic() && m.overrides(o, owner, JavaFrontend.types, false)) {
                        if (!ours(c)) {
                            roots.put(m, o);
                            return o;
                        }
                        root = o;
                    }
                }
            }
        }
        roots.put(m, root);
        return root;
    }

    /**
     * The methods that some class has beside another of the same name and number of parameters, that
     * comes from further up and that they do not override.
     */
    private Set<MethodSymbol> hiding() {
        if (hiding != null) {
            return hiding;
        }
        hiding = new HashSet<>();
        for (ClassSymbol c : classes.keySet()) {
            Map<String, List<MethodSymbol>> all = new HashMap<>();
            for (Type t : JavaFrontend.types.closure(c.type).reverse()) {
                if (!(t.tsym instanceof ClassSymbol above) || !ours(above)) {
                    continue;
                }
                for (Symbol s : above.members().getSymbols(o -> o instanceof MethodSymbol o2 && !o2.isConstructor())) {
                    MethodSymbol m = root((MethodSymbol) s);
                    if (!ours((ClassSymbol) m.owner)) {
                        continue;
                    }
                    List<MethodSymbol> others =
                            all.computeIfAbsent(m.name + "/" + m.type.getParameterTypes().size(), k -> new ArrayList<>());
                    if (others.stream().anyMatch(o -> o.owner != m.owner && !sameFor(c, o, m))) {
                        hiding.add(m);
                    }
                    if (!others.contains(m)) {
                        others.add(m);
                    }
                }
            }
        }
        return hiding;
    }

    /** Whether one method of the class can stand for both. */
    private static boolean sameFor(ClassSymbol c, MethodSymbol a, MethodSymbol b) {
        if (a == b) {
            return true;
        }
        boolean own = a.isStatic() || a.isPrivate() || b.isStatic() || b.isPrivate();
        return !own && JavaFrontend.types.overrideEquivalent(
                JavaFrontend.types.memberType(c.type, a), JavaFrontend.types.memberType(c.type, b));
    }

    /** The class's captured locals: those of enclosing methods that its body names. */
    List<VarSymbol> captures(ClassSymbol c) {
        List<VarSymbol> known = captures.get(c);
        if (known != null) {
            return known;
        }
        List<VarSymbol> found = new ArrayList<>();
        captures.put(c, found);
        JCClassDecl tree = classes.get(c);
        if (tree == null || c.owner.kind == com.sun.tools.javac.code.Kinds.Kind.PCK) {
            return found;
        }
        Set<VarSymbol> own = new HashSet<>();
        new com.sun.tools.javac.tree.TreeScanner() {
            @Override
            public void visitVarDef(JCVariableDecl v) {
                own.add(v.sym);
                super.visitVarDef(v);
            }

            @Override
            public void visitLambda(JCLambda l) {
                // The scanner reads the body first.
                l.params.forEach(p -> own.add(p.sym));
                super.visitLambda(l);
            }

            @Override
            public void visitIdent(JCIdent id) {
                if (id.sym instanceof VarSymbol v && v.owner.kind != com.sun.tools.javac.code.Kinds.Kind.TYP
                        && !own.contains(v) && !found.contains(v) && v.getConstValue() == null
                        && !v.name.contentEquals("this") && !v.name.contentEquals("super")) {
                    found.add(v);
                }
            }

            @Override
            public void visitNewClass(JCNewClass n) {
                super.visitNewClass(n);
                if (n.type.tsym instanceof ClassSymbol k && classes.containsKey(k) && k != c) {
                    for (VarSymbol v : captures(k)) {
                        if (!own.contains(v) && !found.contains(v)) {
                            found.add(v);
                        }
                    }
                }
            }
        }.scan(tree.defs);
        if (c.getSuperclass().tsym instanceof ClassSymbol above && classes.containsKey(above)) {
            captures(above).stream().filter(v -> !own.contains(v) && !found.contains(v)).toList().forEach(found::add);
        }
        return found;
    }

    /** Whether the class's code uses the instance of the class around it. */
    boolean usesOuter(ClassSymbol c) {
        Boolean known = outer.get(c);
        if (known != null) {
            return known;
        }
        outer.put(c, false);
        JCClassDecl tree = classes.get(c);
        if (tree == null || !c.hasOuterInstance()) {
            return false;
        }
        boolean[] uses = {false};
        new com.sun.tools.javac.tree.TreeScanner() {
            @Override
            public void visitIdent(JCIdent id) {
                if (id.sym != null && !id.sym.isStatic() && id.sym.owner instanceof ClassSymbol o
                        && (id.sym instanceof VarSymbol || id.sym instanceof MethodSymbol)
                        && !id.sym.isConstructor() && !c.isSubClass(o, JavaFrontend.types)
                        && !id.name.contentEquals("this") && !id.name.contentEquals("super")
                        && enclosing(c, o)) {
                    uses[0] = true;
                }
            }

            @Override
            public void visitSelect(JCFieldAccess s) {
                if (s.name.contentEquals("this") && s.selected.type.tsym != c) {
                    uses[0] = true;
                }
                super.visitSelect(s);
            }

            @Override
            public void visitNewClass(JCNewClass n) {
                super.visitNewClass(n);
                if (n.type.tsym instanceof ClassSymbol k && k != c && n.encl == null && classes.containsKey(k)
                        && usesOuter(k) && enclosing(c, (ClassSymbol) enclosingClass(k))) {
                    uses[0] = true;
                }
            }

            /** The class above may need the object around it. */
            private void above(ClassSymbol k) {
                if (k.getSuperclass().tsym instanceof ClassSymbol above && classes.containsKey(above) && !qualified().contains(k)
                        && usesOuter(above) && enclosing(c, (ClassSymbol) enclosingClass(above))) {
                    uses[0] = true;
                }
            }

            @Override
            public void visitClassDef(JCClassDecl k) {
                above(k.sym);
                super.visitClassDef(k);
            }
        }.visitClassDef(tree);
        outer.put(c, uses[0]);
        return uses[0];
    }

    private Set<ClassSymbol> qualified;

    /** The classes that say which object is around that of the class above: {@code shop.new Rule() { ... }}, {@code shop.super()}. */
    Set<ClassSymbol> qualified() {
        if (qualified == null) {
            qualified = new HashSet<>();
            classes.forEach((c, tree) -> tree.accept(new com.sun.tools.javac.tree.TreeScanner() {
                @Override
                public void visitNewClass(JCNewClass n) {
                    if (n.encl != null && n.def != null) {
                        qualified.add(n.def.sym);
                    }
                    super.visitNewClass(n);
                }

                @Override
                public void visitApply(JCMethodInvocation m) {
                    if (m.meth instanceof JCFieldAccess f && f.name.contentEquals("super")) {
                        qualified.add(c);
                    }
                    super.visitApply(m);
                }
            }));
        }
        return qualified;
    }

    static Symbol enclosingClass(ClassSymbol c) {
        return c.owner.enclClass();
    }

    /** Whether {@code o}, or a class that extends it, is around {@code c}. */
    static boolean enclosing(ClassSymbol c, ClassSymbol o) {
        for (Symbol at = enclosingClass(c); at instanceof ClassSymbol k; at = enclosingClass(k)) {
            if (k.isSubClass(o, JavaFrontend.types)) {
                return true;
            }
            if (k.owner.kind == com.sun.tools.javac.code.Kinds.Kind.PCK) {
                return false;
            }
        }
        return false;
    }

    /** The method that the program starts with. */
    private MethodSymbol main(String mainClass) {
        MethodSymbol main = null;
        for (var e : classes.entrySet()) {
            for (Symbol s : e.getKey().members().getSymbols()) {
                if (s instanceof MethodSymbol m && m.isStatic() && m.name.contentEquals("main") && main == null
                        && (mainClass == null || e.getKey().getQualifiedName().contentEquals(mainClass)
                        || e.getKey().flatName().contentEquals(mainClass))) {
                    main = m;
                }
            }
        }
        return main;
    }

    /** Whether javac refuses a member that the program can come to. */
    boolean refused() {
        return JavaFrontend.everything ? !broken.isEmpty() : broken.keySet().stream().anyMatch(reached::comesTo);
    }

    String program(String mainClass) {
        MethodSymbol main = main(mainClass);
        if (main == null && !JavaFrontend.everything) {
            JavaFrontend.problem("the program", "no main method" + (mainClass == null ? "" : " in " + mainClass));
            return null;
        }
        String entry = null;
        if (JavaFrontend.everything) {
            reached.everything();
            classes.keySet().stream().filter(reached.created::contains).forEach(this::name);
        } else {
            reached.from(main);
            reached.settle();
            start = (ClassSymbol) main.owner;
            entry = Json.list(List.of(Json.string(name((ClassSymbol) main.owner)), Json.string(methodName(main))));
        }
        JavaOps.stacks = reached.stacks;
        implemented();
        // A class gets into the program when code of another names it.
        Map<ClassSymbol, String> lowered = new HashMap<>();
        List<String> kept = new ArrayList<>();
        for (boolean more = true; more; ) {
            more = false;
            kept.clear();
            for (ClassSymbol c : List.copyOf(names.keySet())) {
                if (classes.containsKey(c) && !lowered.containsKey(c)) {
                    lowered.put(c, new ClassLowering(this, c, classes.get(c)).lower());
                    more = true;
                }
            }
            // It names classes of its own.
            values.emit(kept);
        }
        List<String> output = new ArrayList<>(classes.keySet().stream().filter(lowered::containsKey).map(lowered::get).toList());
        output.addAll(kept);
        // The exceptions that Core's own operations raise, by Core's names for them.
        List<String> failures = new ArrayList<>();
        Map<String, String> raised = new TreeMap<>(JavaOps.FAILURES);
        if (reached.stacks) {
            raised.putAll(Map.of("list.remove_last", "java.util.EmptyStackException", "list.last", "java.util.EmptyStackException"));
        }
        for (var f : raised.entrySet()) {
            ClassSymbol c = JavaFrontend.elements.getTypeElement(f.getValue());
            failures.add(f.getKey());
            failures.add(Json.string(name(c)));
            library.add(c);
        }
        if (library.stream().anyMatch(c -> c.getQualifiedName().contentEquals("java.util.Iterator"))) {
            library.add(JavaFrontend.elements.getTypeElement(CANNOT));
        }
        for (ClassSymbol c : new ArrayList<>(library)) {
            for (Type t = c.type; isException(t); t = JavaFrontend.types.supertype(t)) {
                library.add((ClassSymbol) t.tsym);
            }
        }
        for (ClassSymbol c : library) {
            output.add(libraryClass(c));
        }
        absent.forEach((name, variables) -> output.add(Json.object("name", Json.string(name), "short",
                Json.string(name.substring(name.lastIndexOf('.') + 1)), "kind", "\"Class\"", "params",
                Json.strings(IntStream.range(0, variables).mapToObj(i -> "T" + i).toList()), "abstract", "false", "supers", "[]",
                "fields", "[]", "methods", "[]", "constants", "[]", "absent", "true")));
        List<String> kinds = new ArrayList<>();
        JavaOps.NAMES.forEach((k, v) -> kinds.addAll(List.of(k, Json.string(v))));
        if (!JavaFrontend.raised) {
            JavaFrontend.waiting.forEach(at -> JavaFrontend.leftOut(at,
                    "a handler for a collection that is changed while it is walked: none says so here"));
        }
        return entry == null ? null : Json.object("core", "1", "language", "\"java\"", "overflow", "\"Wrap\"", "manner",
                Json.object("texts", "\"Bare\""), "entry", entry,
                "failures", Json.object(failures.toArray(String[]::new)),
                "messages", Json.object("Arithmetic", Json.string("/ by zero"), "uuid.parse", Json.string("Invalid UUID string: {text}")), "names", Json.object(kinds.toArray(String[]::new)),
                "resources", Json.object(resources()), "containers", Json.object("java.lang.Iterable",
                        Json.object("iterator/0", "\"iter\"", "forEach/1", "\"for_each\"", "java.util.ListWalk.of/1:Iterable",
                                "\"java.util.ListWalk.of/1:Collection\""), "java.util.Iterator", Json.object("hasNext/0", "\"iter.has_next\"",
                                "next/0", "\"iter.next\"", "remove/0", "\"iter.remove\"")),
                "hex", Json.list(JavaFrontend.hex.stream().filter(n -> !JavaFrontend.decimal.contains(n)).map(n -> n.toString()).toList()),
                "open", Json.list(JavaFrontend.open.stream().map(Json::strings).toList()), "classes", Json.list(output)) + "\n";
    }

    /** Whether the number that starts there is written in base 16. */
    static boolean isHex(JCCompilationUnit unit, int at) {
        CharSequence text = JavaFrontend.texts.computeIfAbsent(unit, u -> {
            try {
                return u.sourcefile.getCharContent(true);
            } catch (IOException e) {
                return "";
            }
        });
        return at >= 0 && at + 1 < text.length() && text.charAt(at) == '0' && Character.toLowerCase(text.charAt(at + 1)) == 'x';
    }

    private static String[] resources() {
        List<String> out = new ArrayList<>();
        if (JavaFrontend.asks) {
            JavaFrontend.resources.forEach((name, text) -> out.addAll(List.of(name, Json.string(text))));
        }
        return out.toArray(String[]::new);
    }

    /** What {@code remove} does in an iterator that has none of its own. */
    private String removesNothing() {
        String at = "0";
        String cannot = Json.tuple("Class", Json.string(name(JavaFrontend.elements.getTypeElement(CANNOT))), "[]");
        String word = Json.object("t", "\"Str\"", "l", at, "k", Json.tuple("Str", Json.string("remove")));
        String failure = Json.object("t", cannot, "l", at, "k", Json.node("New", "ctor", "\"library\"", "args", Json.list(List.of(word))));
        return Json.object("name", "\"remove/0\"", "short", "\"remove\"", "kind", "\"Instance\"", "params", "[]", "ret", "\"Void\"",
                "body", Json.list(List.of(Json.object("l", at, "k", Json.tuple("Throw", failure)))), "tparams", "[]", "line", at);
    }

    /** A library interface (its abstract methods) or exception (its place among the others). */
    String libraryClass(ClassSymbol c) {
        List<String> methods = new ArrayList<>();
        ClassLowering in = new ClassLowering(this, c, null);
        boolean exception = isException(c.type);
        if (!exception) {
            for (Symbol s : c.members().getSymbols()) {
                // javac calls a default method abstract, too.
                if (s instanceof MethodSymbol m && (m.flags() & (Flags.ABSTRACT | Flags.DEFAULT)) == Flags.ABSTRACT) {
                    List<String> params = new ArrayList<>();
                    for (VarSymbol p : m.params()) {
                        params.add(Json.object("name", Json.string(p.name.toString()), "ty", in.type(p.type)));
                    }
                    methods.add(Json.object("name", Json.string(m.name + "/" + m.params().size()), "short",
                            Json.string(m.name.toString()), "kind", "\"Instance\"", "params", Json.list(params), "ret",
                            in.type(m.getReturnType()), "body", "null", "tparams", "[]", "line", "0"));
                }
            }
            if (c.getQualifiedName().contentEquals("java.util.Iterator")) {
                methods.add(removesNothing());
            }
        }
        List<String> supers = new ArrayList<>();
        if (exception && !c.getQualifiedName().contentEquals("java.lang.Throwable")) {
            supers.add(in.type(c.getSuperclass()));
        }
        return Json.object("name", Json.string(name(c)), "short", Json.string(c.getSimpleName().toString()), "kind",
                exception ? "\"Exception\"" : "\"Interface\"", "params",
                Json.strings(c.getTypeParameters().stream().map(t -> t.name.toString()).toList()), "abstract",
                exception ? "false" : "true", "supers", Json.list(supers), "fields", "[]", "methods",
                Json.list(methods), "constants", "[]", "file", "\"\"");
    }
}
