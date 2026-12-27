import com.sun.source.tree.*;
import com.sun.tools.javac.code.Flags;
import com.sun.tools.javac.code.Kinds.Kind;
import com.sun.tools.javac.code.Symbol;
import com.sun.tools.javac.code.Symbol.*;
import com.sun.tools.javac.code.Type;
import com.sun.tools.javac.code.Type.*;
import com.sun.tools.javac.code.TypeTag;
import com.sun.tools.javac.tree.JCTree;
import com.sun.tools.javac.tree.JCTree.*;
import com.sun.tools.javac.tree.TreeInfo;
import com.sun.tools.javac.tree.TreeScanner;
import java.util.*;
import java.util.stream.*;

/** Lowers one class: its fields, its methods and their code. */
final class ClassLowering {
    final Lowering all;
    final ClassSymbol self;
    final JCClassDecl tree;
    final Map<VarSymbol, String> locals = new HashMap<>();
    /** Variables of record patterns: the fields that they name. */
    final Map<VarSymbol, String> named = new HashMap<>();
    /** Locals that hold an iterator of the library. */
    final Set<VarSymbol> walkers = new HashSet<>();
    final Map<String, Integer> used = new HashMap<>();
    /** Statements that go before the one being lowered. */
    List<String> before = new ArrayList<>();
    /** The loops and labelled statements around the code, innermost last. */
    final List<JCTree> targets = new ArrayList<>();
    final Map<JCTree, String> labels = new HashMap<>();
    /** The statement or member being lowered, for what is said about it. */
    JCTree here;

    ClassLowering(Lowering all, ClassSymbol self, JCClassDecl tree) {
        this.all = all;
        this.self = self;
        this.tree = tree;
    }

    // ---- reporting

    int line(JCTree at) {
        JCCompilationUnit unit = all.unitOf.get(self);
        return at == null || unit == null || at.getStartPosition() < 0 ? 0 : unit.lineMap.getLineNumber(at.getStartPosition());
    }

    private String place(JCTree at) {
        JCCompilationUnit unit = all.unitOf.get(self);
        return (unit == null ? "" : unit.sourcefile.getName()) + ":" + line(at);
    }

    /** What stands for an expression or a statement that has no counterpart: a marker of its type. */
    String unsupported(JCTree at, String what) {
        return unsupported(at, at instanceof JCExpression e && e.type != null ? e.type : JavaFrontend.symbols.voidType, what);
    }

    String unsupported(JCTree at, Type type, String what) {
        if (JavaFrontend.strict) {
            JavaFrontend.problem(place(at), what);
            return expr("\"Null\"", at, "\"Null\"");
        }
        return marker(at, type, what);
    }

    /** The marker itself: it stands in the program only if something there comes to it. */
    private String marker(JCTree at, Type type, String what) {
        String marker = op(type.hasTag(TypeTag.BOT) ? JavaFrontend.symbols.voidType : type, at, "todo",
                List.of(expr("\"Str\"", at, Json.tuple("Str", Json.string(JavaFrontend.brief(what))))));
        if (type.tsym != null && type.tsym.getQualifiedName().contentEquals("java.util.stream.Collector")) {
            collectors.put(marker, what);
        }
        return marker;
    }

    /** The markers that stand for collectors: what collects into one of them is a marker as a whole. */
    private final Map<String, String> collectors = new HashMap<>();

    /** Says that the program goes without something that no expression stands for. */
    void leftOut(JCTree at, String what) {
        JavaFrontend.leftOut(place(at), what);
    }

    /** Leaves the statement that is being lowered: a part of it has no counterpart. */
    static final class Open extends RuntimeException {
        final String what;

        Open(String what) {
            super(what, null, false, false);
            this.what = what;
        }
    }

    /** What javac says of the member where a marker can stand for what it does, or null. */
    String error(JCTree member) {
        List<String> errors = JavaFrontend.strict ? null : all.broken.get(member);
        return errors == null ? null : errors.getFirst().substring(errors.getFirst().indexOf(": ") + 2).lines().findFirst().orElse("");
    }

    /** Whether javac refuses the member, which is then said. */
    boolean broken(JCTree member) {
        List<String> errors = all.broken.getOrDefault(member, List.of());
        for (String e : errors) {
            int at = e.indexOf(": ");
            JavaFrontend.leftOut(e.substring(0, at), e.substring(at + 2));
        }
        return !errors.isEmpty();
    }

    // ---- types

    /** The type variables of a class: its own, those of the classes around it, and those of the method it is in. */
    List<Type> variables(ClassSymbol c) {
        List<Type> out = new ArrayList<>(c.type.allparams());
        for (Symbol at = c.owner; at != null && at.kind != Kind.PCK; at = at.owner) {
            if (at instanceof MethodSymbol m && m.type != null) {
                out.addAll(m.type.getTypeArguments());
            }
        }
        return out;
    }

    static String variable(Type t) {
        return t.tsym.name + (t.tsym.owner instanceof MethodSymbol m ? "." + m.name : "");
    }

    /** A type without a counterpart: a class with nothing in it stands for it. */
    private String absent(String name, List<Type> given, int count) {
        if (all.absent.putIfAbsent(name, count) == null) {
            leftOut(here == null ? tree : here, "the type " + name);
        }
        List<String> args = new ArrayList<>();
        for (int i = 0; i < count; i++) {
            args.add(i < given.size() ? type(given.get(i)) : "\"Any\"");
        }
        return Json.tuple("Class", Json.string(name), Json.list(args));
    }

    /** The captured types whose bounds are being written. */
    private final Set<Type> inside = new HashSet<>();

    String type(Type t) {
        switch (t.getTag()) {
            case ERROR: return JavaFrontend.strict ? "\"Any\"" : absent(t.tsym.name.toString(), List.of(), 0);
            case VOID: return "\"Void\"";
            case BOOLEAN: return "\"Bool\"";
            case BYTE: return "\"I8\"";
            case SHORT: return "\"I16\"";
            case INT: return "\"I32\"";
            case LONG: return "\"I64\"";
            case CHAR: return "\"Char\"";
            case FLOAT: return "\"F32\"";
            case DOUBLE: return "\"F64\"";
            case BOT: return "\"Null\"";
            case ARRAY: return Json.tuple("Array", type(((ArrayType) t).elemtype));
            case TYPEVAR:
                if (t instanceof CapturedType c) {
                    // `B extends Builder<T, B>` leads back to itself.
                    if (!inside.add(c)) {
                        return "\"Any\"";
                    }
                    String bound = type(c.lower != null && !c.lower.hasTag(TypeTag.BOT) ? c.lower : c.getUpperBound());
                    inside.remove(c);
                    return bound;
                }
                return Json.tuple("Var", Json.string(variable(t)));
            case WILDCARD:
                WildcardType w = (WildcardType) t;
                return w.isUnbound() ? "\"Any\"" : type(w.type);
            case CLASS: break;
            default: return "\"Any\"";
        }
        if (t.isIntersection()) {
            return type(((IntersectionClassType) t).getExplicitComponents().head);
        }
        Type unboxed = JavaFrontend.types.unboxedType(t);
        if (!unboxed.hasTag(TypeTag.NONE)) {
            return Json.tuple("Boxed", type(unboxed));
        }
        ClassSymbol c = (ClassSymbol) t.tsym;
        if (all.ours(c)) {
            List<String> args = new ArrayList<>();
            List<Type> given = t.allparams();
            List<Type> declared = variables(c);
            for (int i = 0; i < declared.size(); i++) {
                args.add(i < given.size() ? type(given.get(i)) : type(declared.get(i)));
            }
            return Json.tuple("Class", Json.string(all.name(c)), Json.list(args));
        }
        if (JavaOps.functional(t) != null) {
            Type descriptor = descriptor(t);
            return Json.tuple("Fn", Json.list(descriptor.getParameterTypes().stream().map(this::type).toList()),
                    type(descriptor.getReturnType()));
        }
        if (Lowering.isException(t)) {
            all.library.add(c);
            return Json.tuple("Class", Json.string(all.name(c)), "[]");
        }
        if (ClassValues.is(t)) {
            return all.values.type();
        }
        if (c.getQualifiedName().contentEquals("java.util.Spliterator")) {
            return type(iterator(t));
        }
        String core = JavaOps.type(c.getQualifiedName().toString());
        if (core == null && c.getQualifiedName().contentEquals("java.lang.Appendable") && all.reached.builds()) {
            return "\"Builder\"";
        }
        if (core == null) {
            if (JavaFrontend.strict) {
                unsupported(here == null ? tree : here, "the type " + c.getQualifiedName());
                return "\"Any\"";
            }
            return absent(c.getQualifiedName().toString(), t.getTypeArguments(), c.getTypeParameters().size());
        }
        List<Type> args = t.getTypeArguments();
        return switch (core) {
            case "List", "Deque", "Set", "Opt", "Iter", "Stream" ->
                    Json.tuple(core, args.isEmpty() ? "\"Any\"" : type(args.get(0)));
            case "Map", "Entry" -> args.size() < 2 ? Json.tuple(core, "\"Any\"", "\"Any\"")
                    : Json.tuple(core, type(args.get(0)), type(args.get(1)));
            // Nobody asks for what gives nothing.
            case "Task" -> Json.tuple(core, args.isEmpty() || args.get(0).isUnbound() || type(args.get(0)).equals(NOTHING) ? "\"Void\"" : type(args.get(0)));
            case "Collector" -> args.size() < 3 ? "\"Any\"" : Json.tuple(core, type(args.get(0)), type(args.get(2)));
            case "OptInt" -> Json.tuple("Opt", "\"I32\"");
            case "OptLong" -> Json.tuple("Opt", "\"I64\"");
            case "OptDouble" -> Json.tuple("Opt", "\"F64\"");
            case "IntStream" -> Json.tuple("Stream", "\"I32\"");
            case "LongStream" -> Json.tuple("Stream", "\"I64\"");
            case "DoubleStream" -> Json.tuple("Stream", "\"F64\"");
            default -> core.startsWith("Lib:") ? Json.tuple("Lib", Json.string(core.substring(4))) : "\"" + core + "\"";
        };
    }

    private static final String NOTHING = Json.tuple("Boxed", "\"Void\"");
    private static final String DOCUMENT = Json.tuple("Lib", "\"Json\"");

    /** A chain of operations, as {@code JavaOps} has it: {@code iter<map.keys<json.object}. */
    private String chain(Type result, JCTree at, String operations, List<String> args) {
        String[] names = operations.split("<");
        for (int i = names.length - 1; i > 0; i--) {
            String type = switch (names[i]) {
                case "json.object" -> Json.tuple("Map", "\"Str\"", DOCUMENT);
                case "json.array" -> Json.tuple("List", DOCUMENT);
                case "map.keys" -> Json.tuple("Set", "\"Str\"");
                case "map.entries" -> Json.tuple("Set", Json.tuple("Entry", "\"Str\"", DOCUMENT));
                case "path.name", "path.absolute" -> Json.tuple("Lib", "\"Path\"");
                case "fs.read_text" -> "\"Str\"";
                case "lines.all" -> Json.tuple("List", "\"Str\"");
                default -> throw new IllegalStateException(names[i]);
            };
            args = List.of(op(type, at, names[i], args));
        }
        return op(result, at, names[0], args);
    }

    /** A call of what only reads and writes documents, without the object that it is called on. */
    private String tool(JCMethodInvocation m, MethodSymbol sym, JCExpression site) {
        if (JavaOps.isTool(m.type)) {
            return expr("\"Any\"", m, "\"Null\"");
        }
        String operation = JavaOps.toolOperation(sym);
        if (operation == null) {
            return unsupported(m, sym.owner.getQualifiedName() + "." + sym.name + " of " + sym.type.getParameterTypes());
        }
        if (operation.equals("text") && site.toString().contains("PrettyPrinter")) {
            operation = "json.pretty";
        }
        return op(m.type, m, operation, arguments(m.args, TreeInfo.symbol(m.meth), m.meth.type, m.varargsElement, m));
    }

    Type descriptor(Type t) {
        return JavaFrontend.types.findDescriptorType(JavaFrontend.types.removeWildcards(t));
    }

    // ---- expressions

    String expr(String type, JCTree at, String kind) {
        return "{\"t\":" + type + ",\"l\":" + line(at) + ",\"k\":" + kind + "}";
    }

    /** The same expression, known to be of another type. */
    String retyped(String e, Type type) {
        return "{\"t\":" + type(type) + e.substring(e.indexOf(",\"l\":"));
    }

    String op(Type type, JCTree at, String name, List<String> args) {
        return op(name.equals("iter") ? walker(type) : type(type), at, name, args);
    }

    String op(String type, JCTree at, String name, List<String> args) {
        return expr(type, at, Json.tuple("Op", Json.string(name), Json.list(args)));
    }

    /** {@code core}, the value of {@code e}, where Java fails if there is none. */
    String needed(String core, JCExpression e) {
        JCExpression bare = TreeInfo.skipParens(e);
        while (bare instanceof JCTypeCast c && !c.type.isPrimitive()) {
            bare = TreeInfo.skipParens(c.expr);
        }
        boolean there = switch (bare) {
            case JCNewClass n -> true;
            case JCNewArray n -> true;
            case JCLambda l -> true;
            case JCMemberReference r -> true;
            case JCBinary b -> true;
            case JCLiteral l -> !l.type.hasTag(TypeTag.BOT);
            default -> TreeInfo.name(bare) != null && (TreeInfo.name(bare).contentEquals("this") || TreeInfo.name(bare).contentEquals("super"));
        };
        if (there || e.type == null || e.type.isPrimitive() || e.type.constValue() != null) {
            return core;
        }
        return needed(core, e.type, e);
    }

    /** The value of a parameter that is not written down, where Java fails if there is none. */
    private String needed(String core, Type type, JCTree at) {
        return op(type, at, "needed", List.of(core));
    }

    /** The arguments of a library operation, of which its code needs some at once. */
    private List<String> demanded(String operation, List<String> args, List<JCExpression> given, int first) {
        if (given == null || given.size() != args.size()) {
            return args;
        }
        List<String> out = new ArrayList<>(args);
        for (int i = 0; i < args.size(); i++) {
            JCExpression e = given.get(i);
            String place = operation + " " + (i + first);
            if (JavaOps.NEEDED_ARGUMENTS.contains(place)) {
                out.set(i, needed(args.get(i), e));
            }
        }
        return out;
    }

    String cast(String e, String to, JCTree at) {
        return expr(to, at, Json.tuple("Cast", e));
    }

    /** {@code e}, of the type {@code from}, where Java converts it to {@code to}. */
    String convert(String e, Type from, Type to, JCTree at) {
        if (to == null || from == null || from.hasTag(TypeTag.BOT) || to.hasTag(TypeTag.VOID)) {
            return e;
        }
        Type fromPrimitive = from.isPrimitive() ? from : JavaFrontend.types.unboxedType(from);
        if (to.isPrimitive()) {
            if (!from.isPrimitive() && !fromPrimitive.hasTag(TypeTag.NONE)) {
                String there = at instanceof JCMemberReference ? needed(e, from, at)
                        : at instanceof JCExpression x && x.type == from ? needed(e, x) : e;
                e = cast(there, type(fromPrimitive), at);
            }
            return fromPrimitive.getTag() == to.getTag() ? e : cast(e, type(to), at);
        }
        if (from.isPrimitive()) {
            Type target = JavaFrontend.types.unboxedType(to);
            if (!target.hasTag(TypeTag.NONE) && target.getTag() != from.getTag()) {
                e = cast(e, type(target), at);
                from = target;
            }
            return cast(e, Json.tuple("Boxed", type(from)), at);
        }
        if (to.tsym.getQualifiedName().contentEquals("java.util.Map.Entry") && all.ours(from.tsym)) {
            return unsupported(at, to, "an object of the program's own that is kept as a Map.Entry");
        }
        if (asList(from, to)) {
            return special(from).isEmpty() ? items(e, from, at) : unsupported(at, to, "a list of the program's own that is kept as a List");
        }
        if (all.asMap(from, to)) {
            return all.leaves(at) && all.plainMap(from) ? all(e, from, to, at) : unsupported(at, to, "a map of the program's own that is kept as one of the library's");
        }
        if (all.asCollections(from, to)) {
            Type of = all.part(from);
            if (!frozen(of) || all.collected(from) != null && !frozen(from)) {
                return unsupported(at, to, "collections of the program's own that are kept as the library's");
            }
            return shared("allOf", all.collected(from) != null ? all(e, from, to, at) : e, all.collected(of).getTypeArguments().head, at);
        }
        if (all.asCollection(from, to)) {
            return frozen(from) ? all(e, from, to, at) : unsupported(at, to, "a collection of the program's own that is kept as one of the library's");
        }
        if (asText(from, to)) {
            return text(e, from, at);
        }
        if (isThread(to) && all.ours(from.tsym)) {
            return op(type(to), at, "thread.of", List.of(e, running(from, at)));
        }
        ClassSymbol elements = all.elements(from, to);
        if (elements != null) {
            // A list beside things of the program's own that one can go over.
            MethodSymbol of = member(elements, "of");
            Type element = JavaFrontend.types.boxedTypeOrType(JavaFrontend.types.asSuper(from, to.tsym).getTypeArguments().head);
            Type method = JavaFrontend.types.subst(((Type.ForAll) of.type).qtype, of.type.getTypeArguments(), com.sun.tools.javac.util.List.of(element));
            return invoke(at, of, method, null, elements.type, null, List.of(e), null, to, false);
        }
        if (JavaOps.functional(to) != null && !all.ours(to.tsym) && all.ours(from.tsym)
                && !(at instanceof JCExpression x && TreeInfo.skipParens(x) instanceof JCNewClass n && onlyFunction(n) != null)) {
            return asFunction(e, from, to, at);
        }
        String documents = Json.tuple("List", DOCUMENT);
        if (!all.ours(to.tsym) && type(from).equals(DOCUMENT)
                && ("List".equals(JavaOps.type(to.tsym.getQualifiedName().toString())) || type(to).equals(documents))) {
            // A document that is gone over like a list: its elements.
            return op(documents, at, "json.array", List.of(e));
        }
        return e;
    }

    /** Whether an object of the program that stands for a text is wanted as one. */
    private boolean asText(Type from, Type to) {
        return to.tsym != null && to.tsym.getQualifiedName().contentEquals("java.lang.CharSequence") && !from.isPrimitive()
                && all.ours(from.tsym) && JavaFrontend.types.isSubtype(JavaFrontend.types.erasure(from), to);
    }

    /** The text that an object of the program stands for: what {@code toString} gives, as it promises. */
    private String text(String e, Type from, JCTree at) {
        MethodSymbol text = member(JavaFrontend.symbols.objectType.tsym, "toString");
        return invoke(at, text, text.type, at instanceof JCExpression x && x.type == from ? needed(e, x) : e, from, null, List.of(), null,
                JavaFrontend.symbols.stringType, false);
    }

    static final String COLLECTION = Library.PREFIX + "java.util.AbstractCollection";

    /** The superclasses of the program's own maps. */
    static final List<String> MAPS = List.of(Library.PREFIX + "java.util.LinkedHashMap", Library.PREFIX + "java.util.HashMap");

    /** Whether a collection says of itself that it cannot be changed: a copy is as good, then. */
    private boolean frozen(Type t) {
        return all.classes.entrySet().stream().filter(c -> c.getKey().isSubClass(t.tsym, JavaFrontend.types)
                || t.tsym.isSubClass(c.getKey(), JavaFrontend.types) && !c.getKey().getQualifiedName().toString().startsWith(Library.PREFIX))
                .flatMap(c -> c.getValue().defs.stream())
                .allMatch(d -> !(d instanceof JCMethodDecl m) || !CHANGES.contains(m.name.toString()) || m.sym.isStatic() || m.body == null
                        || refuses(m.body.stats)
                        || !overridesLibrary(m.sym));
    }

    /** Whether the code of a method only throws, but for where there is nothing to do. */
    private static boolean refuses(List<JCStatement> body) {
        return !body.isEmpty() && body.getLast() instanceof JCThrow && body.subList(0, body.size() - 1).stream().allMatch(s ->
                s instanceof JCIf i && i.elsepart == null && (i.thenpart instanceof JCBlock b && b.stats.size() == 1 ? b.stats.head : i.thenpart)
                        instanceof JCReturn r && (r.expr == null || r.expr instanceof JCLiteral));
    }

    private static final Set<String> CHANGES = Set.of("add", "addAll", "remove", "removeAll", "retainAll", "removeIf", "clear", "set", "sort",
            "replaceAll", "offer", "poll", "push", "pop", "addFirst", "addLast", "removeFirst", "removeLast");

    /** Whether the method is one of the library's collections. */
    private boolean overridesLibrary(MethodSymbol m) {
        for (Type t : JavaFrontend.types.closure(m.owner.type)) {
            for (Symbol s : t.tsym.members().getSymbolsByName(m.name)) {
                if (!all.classes.containsKey(t.tsym) && s instanceof MethodSymbol o && m.overrides(o, (ClassSymbol) m.owner, JavaFrontend.types, false)) {
                    return true;
                }
            }
        }
        return false;
    }

    /** What is in a collection or a map of the program, as one of the library's. */
    private String all(String e, Type from, Type to, JCTree at) {
        Type base = this.all.collected(from) != null ? this.all.collected(from) : this.all.mapped(from);
        MethodSymbol all = member(base.tsym, "all");
        Type list = JavaFrontend.types.memberType(base, all).getReturnType();
        boolean there = this.all.collected(from) == null || at instanceof JCExpression x && TreeInfo.skipParens(x) instanceof JCNewClass;
        String items;
        if (there) {
            items = invoke(at, all, all.type, at instanceof JCExpression x && x.type == from ? needed(e, x) : e, from, null, List.of(), null, list, false);
        } else {
            items = shared("allIn", e, base.getTypeArguments().head, at);
        }
        return switch (JavaOps.type(to.tsym.getQualifiedName().toString())) {
            case "Set" -> op(Json.tuple("Set", type(list.getTypeArguments().head)), at, "set.copy_linked", List.of(items));
            case "Deque" -> op(Json.tuple("Deque", type(list.getTypeArguments().head)), at, "deque.copy", List.of(items));
            default -> items;
        };
    }

    /** A call of a static method of the superclass of the program's own collections, of those of the elements {@code of}. */
    private String shared(String name, String e, Type of, JCTree at) {
        MethodSymbol m = member(JavaFrontend.elements.getTypeElement(COLLECTION), name);
        Type method = JavaFrontend.types.subst(((Type.ForAll) m.type).qtype, m.type.getTypeArguments(), com.sun.tools.javac.util.List.of(of));
        return invoke(at, m, method, null, m.owner.type, null, List.of(e), null, method.getReturnType(), false);
    }

    /** Whether the type is one of the library's lists or sets. */
    private boolean isKept(Type t) {
        return t.tsym != null && !all.ours(t.tsym) && List.of("List", "Set").contains(String.valueOf(JavaOps.type(t.tsym.getQualifiedName().toString())));
    }

    /** What a list or set of the program's own is of the library's, or null. */
    private Type kept(Type t) {
        return all.collected(t) == null ? null : Stream.of("java.util.List", "java.util.Set")
                .map(c -> JavaFrontend.types.asSuper(t, JavaFrontend.elements.getTypeElement(c))).filter(Objects::nonNull).findFirst().orElse(null);
    }

    static final String LIST = Library.PREFIX + "java.util.ArrayList";

    /** What asks a list for something. */
    private static final Set<String> ASKS = Set.of("size", "isEmpty", "contains", "containsAll", "indexOf", "lastIndexOf", "get",
            "getFirst", "getLast", "forEach", "iterator", "listIterator", "stream", "subList", "toArray", "equals", "hashCode", "toString");

    /** Whether a list of the program is wanted as one of the library's. */
    private boolean asList(Type from, Type to) {
        return !all.ours(to.tsym) && listed(from) != null && "List".equals(JavaOps.type(to.tsym.getQualifiedName().toString()));
    }

    /** The methods of lists that a list of the program, or one that extends it, does in its own way. */
    private Set<String> special(Type list) {
        Symbol base = listed(list).tsym;
        Set<String> out = new HashSet<>();
        for (ClassSymbol c : all.classes.keySet()) {
            if (c != base && c.isSubClass(base, JavaFrontend.types)
                    && (c.isSubClass(list.tsym, JavaFrontend.types) || list.tsym.isSubClass(c, JavaFrontend.types))) {
                for (Symbol s : c.members().getSymbols(s -> s instanceof MethodSymbol && !s.isConstructor())) {
                    if (base.members().getSymbolsByName(s.name, o -> o instanceof MethodSymbol).iterator().hasNext()) {
                        out.add(s.name.toString());
                    }
                }
            }
        }
        return out;
    }

    /**
     * A collector into a list of the program, which {@code supplier} makes: it is given all of a list at once. Another
     * collection of the program gets one after another.
     */
    private String gathered(Type collector, String supplier, JCTree at) {
        Type list = collector.getTypeArguments().last();
        Type base = listed(list);
        if (base != null && special(list).stream().anyMatch(n -> n.startsWith("add"))) {
            return unsupported(at, "a collector into a list that adds in a way of its own");
        }
        String into = fresh("list");
        String items = fresh("items");
        Type element = collector.getTypeArguments().head;
        String of = Json.tuple("List", type(element));
        MethodSymbol add = base != null ? added(base.tsym) : member(this.all.collected(list).tsym, "add");
        String all = expr(of, at, Json.tuple("Local", Json.string(items)));
        String item = fresh("item");
        String given = base != null ? all : expr(type(element), at, Json.tuple("Local", Json.string(item)));
        String filled = stmt(at, Json.tuple("Expr", invoke(at, add, JavaFrontend.types.memberType(list, add),
                expr(type(list), at, Json.tuple("Local", Json.string(into))), list, null, List.of(given), null, JavaFrontend.symbols.booleanType, false)));
        List<String> body = List.of(
                stmt(at, Json.node("Let", "name", Json.string(into), "ty", type(list), "init", op(type(list), at, "call", List.of(supplier)))),
                base != null ? filled : stmt(at, Json.node("Each", "label", "null", "name", Json.string(item), "ty", type(element), "over", all,
                        "body", Json.list(List.of(filled)))),
                stmt(at, Json.tuple("Return", expr(type(list), at, Json.tuple("Local", Json.string(into))))));
        String then = expr(Json.tuple("Fn", Json.list(List.of(of)), type(list)), at, Json.node("Lambda", "params",
                Json.list(List.of(Json.object("name", Json.string(items), "ty", of))), "body", Json.list(body)));
        String each = Json.tuple("Collector", type(collector.getTypeArguments().head), of);
        return op(type(collector), at, "into.then", List.of(op(each, at, "into.list", List.of()), then));
    }

    /** The method of a list that adds all of another one. */
    static MethodSymbol added(Symbol list) {
        for (Symbol s : list.members().getSymbolsByName(((ClassSymbol) list).name.table.fromString("addAll"))) {
            if (s instanceof MethodSymbol m && m.params().size() == 1) {
                return m;
            }
        }
        throw new NoSuchElementException("addAll");
    }

    /** Whether the method only goes over its parameter and calls methods of it that are not {@code special}. */
    private boolean onlyAsks(MethodSymbol called, int at, Set<String> special) {
        boolean[] fine = {true};
        for (MethodSymbol m : all.reached.methods) {
            if (m != called && !m.overrides(called, (TypeSymbol) m.owner, JavaFrontend.types, false)) {
                continue;
            }
            JCMethodDecl d = all.reached.declaration(m);
            if (d == null || d.body == null) {
                continue;
            }
            VarSymbol list = d.params.get(at).sym;
            new TreeScanner() {
                boolean is(JCExpression e) {
                    return TreeInfo.skipParens(e) instanceof JCIdent id && id.sym == list;
                }

                @Override
                public void visitApply(JCMethodInvocation m) {
                    if (m.meth instanceof JCFieldAccess f && is(f.selected) && !special.contains(f.name.toString())) {
                        scan(m.args);
                    } else {
                        super.visitApply(m);
                    }
                }

                @Override
                public void visitForeachLoop(JCEnhancedForLoop f) {
                    if (!is(f.expr) || special.contains("iterator")) {
                        scan(f.expr);
                    }
                    scan(f.body);
                }

                @Override
                public void visitIdent(JCIdent id) {
                    fine[0] &= id.sym != list;
                }
            }.scan(d.body);
        }
        return fine[0];
    }

    /** The list that a list of the program is, as a type, or null if it is none. */
    private Type listed(Type t) {
        ClassSymbol base = JavaFrontend.elements.getTypeElement(LIST) instanceof ClassSymbol c ? c : null;
        return base == null || !all.ours(t.tsym) ? null : JavaFrontend.types.asSuper(t, base);
    }

    /** What is in a list of the program. */
    private String items(String e, Type of, JCTree at) {
        Type list = listed(of);
        Symbol field = list.tsym.members().findFirst(self.name.table.fromString("items"));
        return expr(type(JavaFrontend.types.memberType(list, field)), at, Json.node("Field", "obj", e, "class",
                Json.string(all.name((ClassSymbol) list.tsym)), "name", "\"items\""));
    }

    /** An object of the program, {@code e}, where the library's function type {@code to} is wanted: a lambda that calls it. */
    String asFunction(String e, Type from, Type to, JCTree at) {
        MethodSymbol wanted = (MethodSymbol) JavaFrontend.types.findDescriptorSymbol(to.tsym);
        MethodSymbol does = wanted.implementation(from.tsym, JavaFrontend.types, true);
        String object = at instanceof JCMemberReference || e.equals(self(at)) ? e : once(e, (JCExpression) at, from);
        List<Type> given = descriptor(to).getParameterTypes();
        List<String> params = new ArrayList<>();
        List<String> args = new ArrayList<>();
        parameters(given, params, args, at);
        Type produced;
        String body;
        if (does == null || !all.ours(does.owner)) {
            produced = descriptor(to).getReturnType();
            body = left(at, wanted, from, object, args, produced);
        } else {
            Type here = JavaFrontend.types.memberType(from, does);
            produced = here.getReturnType();
            body = invoke(at, does, JavaFrontend.types.erasure(does.type), object, from, null,
                    converted(args, given, here.getParameterTypes(), at), null, produced, false);
        }
        Type result = descriptor(to).getReturnType();
        return function(at, to, params, List.of(stmt(at, result.hasTag(TypeTag.VOID) ? Json.tuple("Expr", body)
                : Json.tuple("Return", convert(body, produced, result, at)))));
    }

    static boolean isThread(Type t) {
        return t.tsym != null && t.tsym.getQualifiedName().contentEquals("java.lang.Thread");
    }

    /** What a thread is given to do: a function, though others keep it as an object of the program's own. */
    private String work(JCExpression e, Type to) {
        JCExpression bare = TreeInfo.skipParens(e);
        given = bare;
        String work = bare instanceof JCLambda || bare instanceof JCMemberReference ? value(bare) : asFunction(value(bare), bare.type, to, bare);
        given = null;
        return work;
    }

    /** The function that is only run, whoever has it. */
    private JCTree given;

    /** What a thread of the class, which is one of the program's own, does when it runs. */
    private String running(Type of, JCTree at) {
        Type runnable = JavaFrontend.elements.getTypeElement("java.lang.Runnable") instanceof ClassSymbol c ? c.type : null;
        MethodSymbol run = ((MethodSymbol) JavaFrontend.types.findDescriptorSymbol(runnable.tsym)).implementation(of.tsym, JavaFrontend.types, true);
        String name = fresh("worker");
        String worker = expr(type(of), at, Json.tuple("Local", Json.string(name)));
        String body = run == null || !all.ours(run.owner) ? unsupported(at, "a thread that has nothing to do")
                : invoke(at, run, JavaFrontend.types.erasure(run.type), worker, of, null, List.of(), null, run.type.getReturnType(), false);
        return expr(Json.tuple("Fn", Json.list(List.of(type(of))), "\"Void\""), at, Json.node("Lambda", "params",
                Json.list(List.of(Json.object("name", Json.string(name), "ty", type(of)))), "body",
                Json.list(List.of(stmt(at, Json.tuple("Expr", body))))));
    }

    /** Whether the type is one of work that can split itself: {@code RecursiveTask} and its like. */
    static boolean isForked(Type t) {
        return t.tsym != null && List.of("java.util.concurrent.RecursiveTask", "java.util.concurrent.RecursiveAction",
                "java.util.concurrent.ForkJoinTask").contains(t.tsym.getQualifiedName().toString());
    }

    /** What such work, which is an object of one of the program's own classes, does when it runs. */
    private String computing(Type of, JCTree at) {
        Type above = JavaFrontend.types.supertype(of);
        while (!isForked(above)) {
            above = JavaFrontend.types.supertype(above);
        }
        MethodSymbol compute = member((ClassSymbol) above.tsym, "compute");
        MethodSymbol own = compute == null ? null : compute.implementation(of.tsym, JavaFrontend.types, true);
        String name = fresh("work");
        String work = expr(type(of), at, Json.tuple("Local", Json.string(name)));
        Type result = own == null ? of : JavaFrontend.types.memberType(of, own).getReturnType();
        String body = own == null || !all.ours(own.owner) ? unsupported(at, "work that has nothing to do")
                : invoke(at, own, JavaFrontend.types.erasure(own.type), work, of, null, List.of(), null, result, false);
        boolean nothing = result.hasTag(TypeTag.VOID);
        return expr(Json.tuple("Fn", Json.list(List.of(type(of))), type(result)), at, Json.node("Lambda", "params",
                Json.list(List.of(Json.object("name", Json.string(name), "ty", type(of)))), "body",
                Json.list(List.of(stmt(at, Json.tuple(nothing ? "Expr" : "Return", body))))));
    }

    /** A call of the method of a library's function type that a class or an interface of the program leaves to those below it. */
    String left(JCTree at, MethodSymbol wanted, Type from, String object, List<String> args, Type result) {
        return expr(type(result), at, Json.node("Call", "class", Json.string(all.name((ClassSymbol) from.tsym)), "on", type(from), "method",
                Json.string(wanted.name + "/" + args.size()), "recv", object, "args", Json.list(args), "direct", "false", "targs", "[]"));
    }

    /** Names for the parameters of a function that the program does not write itself. */
    private void parameters(List<Type> given, List<String> params, List<String> args, JCTree at) {
        for (Type p : given) {
            String name = fresh(given.size() == 1 ? "it" : "abcdefgh".substring(args.size(), args.size() + 1));
            params.add(Json.object("name", Json.string(name), "ty", type(p)));
            args.add(expr(type(p), at, Json.tuple("Local", Json.string(name))));
        }
    }

    /** Whether the expression only follows getters from a variable: {@code world.getGrid()}. */
    private boolean leads(JCExpression e) {
        JCExpression bare = TreeInfo.skipParens(e);
        if (bare instanceof JCIdent) {
            return TreeInfo.symbol(bare) instanceof VarSymbol v && (v.flags() & (Flags.FINAL | Flags.EFFECTIVELY_FINAL)) != 0
                    || TreeInfo.name(bare).contentEquals("this");
        }
        return bare instanceof JCMethodInvocation m && m.args.isEmpty() && m.meth instanceof JCFieldAccess f
                && f.sym instanceof MethodSymbol g && !g.isStatic() && all.ours(g.owner)
                && (g.name.toString().startsWith("get") || ((ClassSymbol) g.owner).isRecord()) && leads(f.selected);
    }

    /** The locals with what a field held when a statement began. */
    private final Map<String, String> kept = new HashMap<>();
    /** What the method calls values of the types that it tests for, where they have no name of their own in the core. */
    private final List<String> tests = new ArrayList<>();

    /** {@code value}, that of {@code e}, for a function that is made here: worked out now, and not at each call. */
    String once(String value, JCExpression e, Type type) {
        JCExpression bare = TreeInfo.skipParens(e);
        Symbol named = TreeInfo.symbol(bare);
        boolean stays = bare.type.constValue() != null || TreeInfo.name(bare) != null && TreeInfo.name(bare).contentEquals("this")
                || (bare instanceof JCIdent || bare instanceof JCFieldAccess f && (named.isStatic() || TreeInfo.name(f.selected) != null
                        && TreeInfo.name(f.selected).contentEquals("this")))
                && named instanceof VarSymbol v && (v.flags() & (Flags.FINAL | Flags.EFFECTIVELY_FINAL)) != 0;
        if (stays || leads(bare)) {
            return value;
        }
        boolean field = bare instanceof JCIdent || bare instanceof JCFieldAccess f && !named.isStatic() && f.selected instanceof JCIdent of
                && (of.name.contentEquals("this") || of.sym instanceof VarSymbol o && (o.flags() & (Flags.FINAL | Flags.EFFECTIVELY_FINAL)) != 0
                        && here != null && o.pos < here.getStartPosition());
        if (field && named instanceof VarSymbol v && here != null && earlier(here, bare).stream().noneMatch(t -> all.statics.sets(t, v))) {
            if (usedUp(here, e) && !all.statics.sets(here, v)) {
                return value;
            }
            // The variable has the same value when the statement begins.
            String asked = bare.toString();
            String name = kept.get(asked);
            if (name == null || before.stream().noneMatch(s -> s.contains("{\"Let\":{\"name\":" + Json.string(kept.get(asked)) + ","))) {
                name = fresh(v.name.toString());
                kept.put(asked, name);
                before.add(stmt(e, Json.node("Let", "name", Json.string(name), "ty", type(type), "init", value(bare))));
            }
            return needed(expr(type(type), e, Json.tuple("Local", Json.string(name))), bare);
        }
        if (!first(here, bare) && !(bare instanceof JCNewClass made && all.statics.keeps(made))) {
            return unsupported(e, "a function of an object that is worked out in the middle of a statement");
        }
        String name = fresh("object");
        before.add(stmt(e, Json.node("Let", "name", Json.string(name), "ty", type(type), "init", value)));
        return expr(type(type), e, Json.tuple("Local", Json.string(name)));
    }

    /**
     * Whether the function that calls something on {@code e} is only called while the statement runs: a stream or a
     * container of the library gets it, and what the statement makes of that is no stream.
     */
    private static boolean usedUp(JCTree statement, JCTree e) {
        boolean[] found = new boolean[1];
        new com.sun.tools.javac.tree.TreeScanner() {
            /** The call around the one that is looked at, and whether its chain ends in something that calls nothing later. */
            private JCMethodInvocation around;
            private boolean ends;

            @Override
            public void visitApply(JCMethodInvocation call) {
                JCMethodInvocation outer = around;
                boolean before = ends;
                if (!(outer != null && outer.meth instanceof JCFieldAccess f && f.selected == call)) {
                    String gives = call.type.tsym.getQualifiedName().toString();
                    ends = !gives.startsWith("java.util.stream.") && !gives.startsWith("java.util.function.")
                            && !List.of("java.util.Comparator", "java.util.Iterator").contains(gives);
                }
                found[0] |= ends && TreeInfo.symbol(call.meth) instanceof MethodSymbol m
                        && m.owner.getQualifiedName().toString().startsWith("java.util.")
                        && call.args.stream().anyMatch(a -> a instanceof JCMemberReference r && r.expr == e);
                around = call;
                super.visitApply(call);
                around = outer;
                ends = before;
            }
        }.scan(statement);
        return found[0];
    }

    /** The parts of the statement that run before {@code e}: all of it where some can run again, or {@code e} later. */
    private static List<JCTree> earlier(JCTree statement, JCTree e) {
        if (!(statement instanceof JCExpressionStatement || statement instanceof JCVariableDecl || statement instanceof JCReturn
                || statement instanceof JCThrow || statement instanceof JCIf)) {
            return List.of(statement);
        }
        List<JCTree> out = new ArrayList<>();
        new com.sun.tools.javac.tree.TreeScanner() {
            private boolean found;

            @Override
            public void visitLambda(JCLambda l) {
                super.visitLambda(l);
                if (found) {
                    out.add(statement);
                }
            }

            @Override
            public void scan(JCTree t) {
                if (t == null || found) {
                    return;
                }
                int inside = out.size();
                found = t == e;
                super.scan(t);
                if (!found) {
                    out.subList(inside, out.size()).clear();
                    out.add(t);
                }
            }
        }.scan(statement);
        return out;
    }

    /** Whether the statement always runs {@code e}, once, and code of the program's own before it only in {@code e}. */
    private boolean first(JCTree statement, JCTree e) {
        boolean[] found = new boolean[2];
        new com.sun.tools.javac.tree.TreeScanner() {
            private boolean effects;
            private int sometimes;

            @Override
            public void scan(JCTree t) {
                if (t == e) {
                    found[0] = true;
                    found[1] = sometimes == 0 && !effects;
                } else if (!found[0]) {
                    super.scan(t);
                    effects |= !found[0] && (t instanceof JCMethodInvocation m && all.ours(TreeInfo.symbol(m.meth).owner)
                            || t instanceof JCNewClass n && all.ours(n.constructor.owner) || t instanceof JCAssign
                            || t instanceof JCAssignOp || t instanceof JCUnary u && u.getTag().isIncOrDecUnaryOp());
                }
            }

            private void maybe(JCTree... parts) {
                sometimes++;
                for (JCTree t : parts) {
                    scan(t);
                }
                sometimes--;
            }

            @Override
            public void visitConditional(JCConditional c) {
                scan(c.cond);
                maybe(c.truepart, c.falsepart);
            }

            @Override
            public void visitBinary(JCBinary b) {
                scan(b.lhs);
                if (b.hasTag(JCTree.Tag.AND) || b.hasTag(JCTree.Tag.OR)) {
                    maybe(b.rhs);
                } else {
                    scan(b.rhs);
                }
            }

            @Override
            public void visitWhileLoop(JCWhileLoop l) {
                maybe(l.cond, l.body);
            }

            @Override
            public void visitDoLoop(JCDoWhileLoop l) {
                maybe(l.body, l.cond);
            }

            @Override
            public void visitForLoop(JCForLoop l) {
                scan(l.init);
                sometimes++;
                scan(l.cond);
                scan(l.step);
                scan(l.body);
                sometimes--;
            }

            @Override
            public void visitSwitchExpression(JCSwitchExpression s) {
                scan(s.selector);
                sometimes++;
                scan(s.cases);
                sometimes--;
            }

            @Override
            public void visitLambda(JCLambda l) {
                // The body of a lambda that is one expression takes the place of the statement.
                boolean outer = effects;
                int around = sometimes;
                effects = false;
                sometimes = 0;
                super.visitLambda(l);
                effects = outer;
                sometimes = around;
            }
        }.scan(statement);
        return found[1];
    }

    String value(JCExpression e, Type to) {
        if (to != null && !to.isPrimitive() && ClassValues.is(e.type) && ClassValues.direct(e)) {
            return all.values.kept(this, e);
        }
        return convert(value(e), e.type, to, e);
    }

    String walker(Type iterator) {
        return Json.tuple("Iter", iterator.getTypeArguments().isEmpty() ? "\"Any\"" : type(iterator.getTypeArguments().head));
    }

    String local(VarSymbol v, JCTree at) {
        if (walkers.contains(v)) {
            return expr(walker(v.type), at, Json.tuple("Local", Json.string(locals.get(v))));
        }
        if (named.containsKey(v)) {
            return named.get(v);
        }
        String name = locals.get(v);
        if (name == null && all.captures(self).contains(v)) {
            return early ? expr(type(v.type), at, Json.tuple("Local", Json.string(v.name.toString())))
                    : expr(type(v.type), at, Json.node("Field", "obj", self(at), "class", Json.string(all.name(keeper(self, v))),
                            "name", Json.string(v.name.toString())));
        }
        if (name == null) {
            name = declare(v);
        }
        return expr(type(v.type), at, Json.tuple("Local", Json.string(name)));
    }

    String declare(VarSymbol v) {
        return declare(v, v.name.toString());
    }

    String declare(VarSymbol v, String base) {
        String name = fresh(base.isEmpty() ? "ignored" : base);
        if (v != null) {
            locals.put(v, name);
        }
        return name;
    }

    /** What the constructor above calls the parameter that an anonymous class's constructor hands on to it. */
    String handedOn(JCMethodDecl m, int i) {
        String own = m.params.get(i).name.toString();
        if (m.sym.isConstructor() && m.body != null && m.body.stats.head instanceof JCExpressionStatement x
                && x.expr instanceof JCMethodInvocation call && TreeInfo.symbol(call.meth) instanceof MethodSymbol above) {
            int first = m.params.size() - above.params().size();
            if (first == 1 && i == 0) {
                String around = lower(Lowering.enclosingClass((ClassSymbol) above.owner).name.toString());
                return around.isEmpty() ? own : around;
            }
            if (first >= 0 && i >= first && all.ours(above.owner)) {
                return above.params().get(i - first).name.toString();
            }
        }
        return own;
    }

    /** A name for a local that no other local of the method has: {@code i}, {@code i#2}, ... */
    String fresh(String base) {
        int n = used.merge(base, 1, Integer::sum);
        return n == 1 ? base : base + "#" + n;
    }

    String self(JCTree at) {
        return expr(type(self.type), at, "\"This\"");
    }

    /** The instance of {@code owner} that a member named without a receiver belongs to. */
    String receiver(ClassSymbol owner, JCTree at) {
        return around(owner, at, false);
    }

    /** Whether the code runs before the constructor above: what is around the object is in the parameters only. */
    private boolean early;

    /** The class above, or {@code c} itself, whose field has the object around one of {@code c}, or the captured local. */
    ClassSymbol keeper(ClassSymbol c, VarSymbol captured) {
        ClassSymbol out = c;
        for (Type t = c.getSuperclass(); t.tsym instanceof ClassSymbol above; t = above.getSuperclass()) {
            if (all.classes.containsKey(above) && (captured != null ? all.captures(above).contains(captured) : all.usesOuter(above)
                    && Lowering.enclosingClass(above) == Lowering.enclosingClass(c) && !all.qualified().contains(c)
                    && JavaFrontend.types.isSameType(t.getEnclosingType(), c.type.getEnclosingType()))) {
                out = above;
            }
        }
        return out;
    }

    private static final Map<MethodSymbol, Optional<Type>> WIDER = new HashMap<>();

    /** What a method gives by the one above it that gives a value of any kind, where it names the kind itself; or null. */
    Type wider(MethodSymbol m) {
        if (m.isStatic() || m.isConstructor() || m.type.getReturnType().isPrimitiveOrVoid()) {
            return null;
        }
        var known = WIDER.get(m);
        if (known == null) {
            Type found = null;
            for (Type above : JavaFrontend.types.closure(m.owner.type)) {
                for (Symbol s : above.tsym.members().getSymbolsByName(m.name)) {
                    if (s != m && found == null && all.classes.containsKey(above.tsym) && s instanceof MethodSymbol o
                            && m.overrides(o, (ClassSymbol) m.owner, JavaFrontend.types, false)) {
                        Type given = JavaFrontend.types.memberType(m.owner.type, o).getReturnType();
                        found = type(given).equals("\"Any\"") && !type(m.type.getReturnType()).equals("\"Any\"") ? given : null;
                    }
                }
            }
            WIDER.put(m, known = Optional.ofNullable(found));
        }
        return known.orElse(null);
    }

    /** The field with the object around one of {@code c}: {@code outer}, or its kind where the class above has such a field. */
    String outer(ClassSymbol c) {
        ClassSymbol keeper = keeper(c, null);
        if (keeper != c) {
            return outer(keeper);
        }
        String around = lower(Lowering.enclosingClass(c).name.toString());
        for (Type t = c.getSuperclass(); t.tsym instanceof ClassSymbol above; t = above.getSuperclass()) {
            if (all.classes.containsKey(above) && all.usesOuter(above) && !around.isEmpty()
                    && all.captures(c).stream().noneMatch(v -> v.name.contentEquals(around))) {
                return around;
            }
        }
        return named(c, "outer") && !around.isEmpty() && !named(c, around) ? around : "outer";
    }

    /** Whether the class, or one above or below it, has a field of the name, or the class a captured local. */
    private boolean named(ClassSymbol c, String name) {
        return all.captures(c).stream().anyMatch(v -> v.name.contentEquals(name)) || all.classes.keySet().stream()
                .filter(k -> k.isSubClass(c, JavaFrontend.types) || c.isSubClass(k, JavaFrontend.types))
                .anyMatch(k -> k.members().findFirst(k.name.table.fromString(name), s -> s instanceof VarSymbol v && !v.isStatic()) != null);
    }

    static String lower(String name) {
        return name.isEmpty() ? name : Character.toLowerCase(name.charAt(0)) + name.substring(1);
    }

    /** The innermost instance around the code that is an {@code owner}; {@code exact}: whose own code is around, not a subclass's. */
    String around(ClassSymbol owner, JCTree at, boolean exact) {
        String e = self(at);
        ClassSymbol c = self;
        while (exact ? c != owner : !c.isSubClass(owner, JavaFrontend.types)) {
            Symbol around = Lowering.enclosingClass(c);
            if (!(around instanceof ClassSymbol k)) {
                return unsupported(at, "a member of " + owner + " used where no instance of it is around");
            }
            e = expr(type(k.type), at, early && c == self ? Json.tuple("Local", Json.string(outer(c)))
                    : Json.node("Field", "obj", e, "class", Json.string(all.name(keeper(c, null))), "name", Json.string(outer(c))));
            c = k;
        }
        return e;
    }

    String literal(Object value, Type type, JCTree at) {
        String t = type(type);
        return switch (type.getTag()) {
            case BOOLEAN -> expr(t, at, Json.tuple("Bool", value instanceof Boolean b ? b.toString() : ((Number) value).intValue() != 0 ? "true" : "false"));
            case CHAR -> expr(t, at, Json.tuple("Char", Integer.toString(value instanceof Character c ? c : ((Number) value).intValue())));
            case FLOAT -> expr(t, at, Json.tuple("Float", Json.string(Float.toString(((Number) value).floatValue()))));
            case DOUBLE -> expr(t, at, Json.tuple("Float", Json.string(Double.toString(((Number) value).doubleValue()))));
            case BYTE, SHORT, INT, LONG -> expr(t, at, Json.tuple("Int", Long.toString(((Number) value).longValue())));
            default -> {
                if (value.toString().codePoints().anyMatch(c -> c >= Character.MIN_SURROGATE && c <= Character.MAX_SURROGATE)) {
                    yield unsupported(at, "a text with half of a character");
                }
                JavaFrontend.resource(value.toString());
                yield expr(t, at, Json.tuple("Str", Json.string(value.toString())));
            }
        };
    }

    private String written(JCLiteral l) {
        written(l, l.getValue());
        return literal(l.getValue(), l.type, l);
    }

    /** Remembers whether the source writes a whole number, or what it is worked out from, in base 16. */
    private void written(JCTree e, Object value) {
        JCCompilationUnit unit = all.unitOf.get(self);
        if (unit == null || !(value instanceof Integer || value instanceof Long)) {
            return;
        }
        boolean[] hex = {false};
        new com.sun.tools.javac.tree.TreeScanner() {
            @Override
            public void visitLiteral(JCLiteral l) {
                hex[0] |= l.typetag != TypeTag.CLASS && Lowering.isHex(unit, l.getStartPosition());
            }
        }.scan(e);
        (hex[0] ? JavaFrontend.hex : JavaFrontend.decimal).add(((Number) value).longValue());
    }

    /** Whether the expression names a constant of the program, which the output keeps by its name. */
    boolean namesConstant(JCTree e) {
        boolean[] found = {false};
        new com.sun.tools.javac.tree.TreeScanner() {
            @Override
            public void visitIdent(JCIdent id) {
                found[0] |= id.sym instanceof VarSymbol v && (v.owner.kind != Kind.TYP || all.classes.containsKey(v.owner));
            }

            @Override
            public void visitSelect(JCFieldAccess s) {
                found[0] |= s.sym instanceof VarSymbol v && all.classes.containsKey(v.owner);
            }
        }.scan(e);
        return found[0];
    }

    String value(JCExpression e) {
        if (e.type != null && e.type.isErroneous()) {
            return unsupported(e, "a class that is missing");
        }
        Object constant = e.type == null ? null : e.type.constValue();
        if (constant != null && !(e instanceof JCLiteral) && !namesConstant(e)) {
            written(e, constant);
            return literal(constant, e.type, e);
        }
        return switch (e) {
            case JCParens p -> value(p.expr);
            case JCLiteral l -> l.type.hasTag(TypeTag.BOT) ? expr("\"Null\"", l, "\"Null\"") : written(l);
            case JCIdent id -> ident(id);
            case JCFieldAccess s -> select(s);
            case JCBinary b -> binary(b);
            case JCUnary u -> unary(u);
            case JCAssign a -> {
                foundFirst(a.lhs, a.rhs);
                yield expr(type(a.type), a, Json.node("Assign", "target", target(a.lhs), "value", value(a.rhs, a.lhs.type)));
            }
            case JCAssignOp a -> compound(a);
            case JCConditional c -> expr(type(c.type), c, Json.node("Cond", "c", value(c.cond), "t", value(c.truepart, c.type),
                    "e", value(c.falsepart, c.type)));
            case JCTypeCast c when c.type instanceof ArrayType && TreeInfo.skipParens(c.expr) instanceof JCMethodInvocation m
                    && isNewInstance(m) && quiet(m.args.head) ->
                // `(T[]) Array.newInstance(type, n)`: the cast says what it holds.
                expr(type(c.type), c, Json.tuple("NewArray", Json.list(List.of(value(m.args.get(1), JavaFrontend.symbols.intType)))));
            // `(Object) items` chooses among methods of one name, and the value stays what it was.
            case JCTypeCast c when c.type.tsym == JavaFrontend.symbols.objectType.tsym && !c.expr.type.isPrimitive()
                    && !c.expr.type.hasTag(TypeTag.BOT) -> value(c.expr);
            case JCTypeCast c -> c.expr.type.isPrimitive() || c.type.isPrimitive() ? value(c.expr, c.type)
                    : cast(value(c.expr), type(c.type), c);
            case JCInstanceOf i -> instance(i);
            case JCArrayAccess a -> expr(type(a.type), a, Json.node("Index", "array", object(a.indexed), "index",
                    value(a.index, JavaFrontend.symbols.intType)));
            case JCMethodInvocation m -> call(m);
            case JCNewClass n -> create(n);
            case JCNewArray n -> array(n);
            case JCLambda l -> lambda(l);
            case JCMemberReference r -> reference(r);
            case JCSwitchExpression s -> match(s, s.selector, s.cases, s.type);
            default -> unsupported(e, "the expression " + e.getKind());
        };
    }

    String ident(JCIdent id) {
        if (id.name.contentEquals("this") || id.name.contentEquals("super")) {
            return self(id);
        }
        if (id.sym instanceof VarSymbol v) {
            return v.owner.kind == Kind.TYP ? field(v, null, id) : v.getConstValue() != null && !locals.containsKey(v)
                    ? literal(v.getConstValue(), v.type, id) : local(v, id);
        }
        return unsupported(id, "the name " + id);
    }

    String select(JCFieldAccess s) {
        if (s.name.contentEquals("this")) {
            return around((ClassSymbol) s.selected.type.tsym, s, true);
        }
        if (s.name.contentEquals("length") && s.selected.type.hasTag(TypeTag.ARRAY)) {
            return op(s.type, s, "array.len", List.of(needed(value(s.selected), s.selected)));
        }
        if (s.name.contentEquals("class")) {
            return op("\"Any\"", s, "class_of", List.of(expr("\"Str\"", s, Json.tuple("Str", Json.string(type(s.selected.type))))));
        }
        if (s.sym instanceof VarSymbol v) {
            return field(v, v.isStatic() ? null : object(s.selected), s);
        }
        return unsupported(s, "the name " + s);
    }

    String field(VarSymbol named, String object, JCTree at) {
        // A static import of an inherited field gives it the class that the import names.
        VarSymbol v = (VarSymbol) named.baseSymbol();
        ClassSymbol owner = (ClassSymbol) v.owner;
        if (!all.classes.containsKey(owner)) {
            if (v.getConstValue() != null) {
                return literal(v.getConstValue(), v.type, at);
            }
            if (owner.getQualifiedName().contentEquals("java.lang.Boolean") && (v.name.contentEquals("TRUE") || v.name.contentEquals("FALSE"))) {
                Type truth = JavaFrontend.symbols.booleanType;
                return convert(expr("\"Bool\"", at, Json.tuple("Bool", v.name.contentEquals("TRUE") ? "true" : "false")), truth, v.type, at);
            }
            if (owner.getQualifiedName().contentEquals("java.math.BigInteger")) {
                int number = List.of("ZERO", "ONE", "TWO").indexOf(v.name.toString());
                if (number >= 0 || v.name.contentEquals("TEN")) {
                    String of = expr("\"I64\"", at, Json.tuple("Int", Integer.toString(number >= 0 ? number : 10)));
                    return op(v.type, at, "big.of", List.of(of));
                }
            }
            if (owner.getQualifiedName().contentEquals("java.lang.System") && v.name.contentEquals("in")) {
                // What reads it is what the program has of it.
                return expr("\"Str\"", at, Json.tuple("Str", Json.string("")));
            }
            if (owner.type.tsym == JavaFrontend.symbols.stringType.tsym && v.name.contentEquals("CASE_INSENSITIVE_ORDER")) {
                List<String> texts = Stream.of("a", "b").map(n -> expr("\"Str\"", at, Json.tuple("Local", Json.string(n)))).toList();
                return expr(type(v.type), at, Json.node("Lambda", "params", Json.list(List.of(Json.object("name", "\"a\"", "ty", "\"Str\""),
                        Json.object("name", "\"b\"", "ty", "\"Str\""))), "body", Json.list(List.of(stmt(at, Json.tuple("Return",
                        op("\"I32\"", at, "str.compare_ignore_case", texts)))))));
            }
            if (owner.getQualifiedName().contentEquals(JavaOps.CHARACTERISTICS)) {
                return literal(v.name.toString(), JavaFrontend.symbols.stringType, at);
            }
            if (owner.getQualifiedName().contentEquals("java.nio.charset.StandardCharsets")) {
                return literal(v.name.toString().replace('_', '-'), JavaFrontend.symbols.stringType, at);
            }
            if (owner.getQualifiedName().contentEquals("java.io.File") && v.name.contentEquals("pathSeparator")) {
                return literal(":", JavaFrontend.symbols.stringType, at);
            }
            if (owner.getQualifiedName().contentEquals("java.io.File") && v.name.toString().startsWith("separator")) {
                return op(type(v.type), at, v.name.contentEquals("separator") ? "path.separator" : "path.separator_char", List.of());
            }
            if (owner.getQualifiedName().contentEquals("java.util.Locale") && locale(v.name.toString()) instanceof String known) {
                return literal(known, JavaFrontend.symbols.stringType, at);
            }
            return unsupported(at, "the library field " + owner.getQualifiedName() + "." + v.name);
        }
        Type type = at instanceof JCExpression e && e.type != null ? e.type : v.type;
        if (v.getKind() == javax.lang.model.element.ElementKind.ENUM_CONSTANT) {
            return expr(type(owner.type), at, Json.node("Enum", "class", Json.string(all.name(owner)), "name", Json.string(v.name.toString())));
        }
        if (v.isStatic() && v.getConstValue() == null && owner != self && all.statics.late(owner)) {
            return added(owner, "<get " + v.name + ">", type(type), List.of(), at);
        }
        if (v.isStatic()) {
            return expr(type(type), at, Json.node("Static", "class", Json.string(all.name(owner)), "name", Json.string(v.name.toString())));
        }
        return expr(type(type), at, Json.node("Field", "obj", object == null ? receiver(owner, at) : object, "class",
                Json.string(all.name(owner)), "name", Json.string(v.name.toString())));
    }

    static final Map<JCTree.Tag, String> OPERATORS = Map.ofEntries(Map.entry(JCTree.Tag.PLUS, "Add"),
            Map.entry(JCTree.Tag.MINUS, "Sub"), Map.entry(JCTree.Tag.MUL, "Mul"), Map.entry(JCTree.Tag.DIV, "Div"),
            Map.entry(JCTree.Tag.MOD, "Rem"), Map.entry(JCTree.Tag.BITAND, "And"), Map.entry(JCTree.Tag.BITOR, "Or"),
            Map.entry(JCTree.Tag.BITXOR, "Xor"), Map.entry(JCTree.Tag.SL, "Shl"), Map.entry(JCTree.Tag.SR, "Shr"),
            Map.entry(JCTree.Tag.USR, "UShr"), Map.entry(JCTree.Tag.LT, "Lt"), Map.entry(JCTree.Tag.LE, "Le"),
            Map.entry(JCTree.Tag.GT, "Gt"), Map.entry(JCTree.Tag.GE, "Ge"), Map.entry(JCTree.Tag.EQ, "Eq"),
            Map.entry(JCTree.Tag.NE, "Ne"));

    static boolean isChars(Type t) {
        return t instanceof ArrayType a && a.elemtype.hasTag(TypeTag.CHAR);
    }

    static int indexOf(List<Type> types, java.util.function.Predicate<Type> test) {
        return IntStream.range(0, types.size()).filter(i -> test.test(types.get(i))).findFirst().orElse(-1);
    }

    boolean isString(Type t) {
        return t.tsym != null && t.tsym.getQualifiedName().contentEquals("java.lang.String");
    }

    void parts(JCExpression e, List<String> out) {
        JCExpression bare = TreeInfo.skipParens(e);
        if (bare instanceof JCBinary b && b.hasTag(JCTree.Tag.PLUS) && isString(b.type)
                && (b.type.constValue() == null || namesConstant(b))) {
            parts(b.lhs, out);
            // `a + (b + c)` is one text; `1 + 2 + "a"` adds first, which is a sum of its own here.
            parts(b.rhs, out);
        } else {
            out.add(value(bare));
        }
    }

    String binary(JCBinary b) {
        if (b.hasTag(JCTree.Tag.AND) || b.hasTag(JCTree.Tag.OR)) {
            return expr("\"Bool\"", b, Json.node("Logic", "and", b.hasTag(JCTree.Tag.AND) ? "true" : "false", "l",
                    value(b.lhs, b.type), "r", value(b.rhs, b.type)));
        }
        if (b.hasTag(JCTree.Tag.PLUS) && isString(b.type)) {
            List<String> parts = new ArrayList<>();
            parts(b, parts);
            return expr("\"Str\"", b, Json.tuple("Concat", Json.list(parts)));
        }
        List<Type> operands = b.operator.type.getParameterTypes();
        boolean references = !b.lhs.type.isPrimitive() && !b.rhs.type.isPrimitive();
        if (references && (b.hasTag(JCTree.Tag.EQ) || b.hasTag(JCTree.Tag.NE))) {
            if (ClassValues.is(b.lhs.type) && ClassValues.is(b.rhs.type) && !(ClassValues.direct(b.lhs) && ClassValues.direct(b.rhs))) {
                return expr("\"Bool\"", b, Json.node("Binary", "op", Json.string(OPERATORS.get(b.getTag())), "l",
                        value(b.lhs, b.lhs.type), "r", value(b.rhs, b.rhs.type)));
            }
            if (!b.lhs.type.hasTag(TypeTag.BOT) && !b.rhs.type.hasTag(TypeTag.BOT)
                    && (!JavaFrontend.types.unboxedType(b.lhs.type).hasTag(TypeTag.NONE) || isString(b.lhs.type))) {
                // Which object holds a text or a number says nothing about it: the program means the value.
                String same = op("\"Bool\"", b, "equals", List.of(value(b.lhs), value(b.rhs)));
                return b.hasTag(JCTree.Tag.EQ) ? same : expr("\"Bool\"", b, Json.node("Unary", "op", "\"Not\"", "e", same));
            }
            return expr("\"Bool\"", b, Json.node("Binary", "op", Json.string(OPERATORS.get(b.getTag())), "l", value(b.lhs), "r", value(b.rhs)));
        }
        return expr(type(b.type), b, Json.node("Binary", "op", Json.string(OPERATORS.get(b.getTag())), "l",
                value(b.lhs, operands.get(0)), "r", value(b.rhs, operands.get(1))));
    }

    /** The place that an assignment writes to. */
    String target(JCExpression e) {
        if (TreeInfo.symbol(e) instanceof VarSymbol v && v.isStatic() && v.owner instanceof ClassSymbol c && c != self
                && all.statics.late(c)) {
            if (here == null || !first(here, e) || !quiet(given(e))) {
                return unsupported(e, "a change of " + c.name + "." + v.name + ", whose class has static code that can be seen");
            }
            before.add(stmt(e, Json.tuple("Expr", added(c, "<start>", "\"Void\"", List.of(), e))));
            return expr(type(v.type), e, Json.node("Static", "class", Json.string(all.name(c)), "name", Json.string(v.name.toString())));
        }
        return value(e);
    }

    /** What is assigned to the place, or null where it is changed in another way. */
    private JCExpression given(JCExpression place) {
        JCExpression[] found = new JCExpression[1];
        new com.sun.tools.javac.tree.TreeScanner() {
            @Override
            public void visitAssign(JCAssign a) {
                super.visitAssign(a);
                found[0] = a.lhs == place ? a.rhs : found[0];
            }
        }.scan(here);
        return found[0];
    }

    /** The method of the name beside this one that takes a collection. */
    static MethodSymbol ofCollection(Symbol method) {
        for (Symbol of : method.owner.members().getSymbolsByName(method.name)) {
            if (of.type.getParameterTypes().head.tsym.getQualifiedName().contentEquals("java.util.Collection")) {
                return (MethodSymbol) of;
            }
        }
        throw new IllegalStateException("no " + method.name + " for a collection");
    }

    /** Whether the call is {@code Array.newInstance(type, n)}. */
    private static boolean isNewInstance(JCMethodInvocation m) {
        return TreeInfo.symbol(m.meth) instanceof MethodSymbol s && s.owner.getQualifiedName().contentEquals("java.lang.reflect.Array")
                && s.name.contentEquals("newInstance") && m.args.size() == 2 && m.args.get(1).type.isIntegral();
    }

    /** Whether nobody can see when the value is worked out. */
    static boolean quiet(JCExpression value) {
        boolean[] seen = new boolean[1];
        new com.sun.tools.javac.tree.TreeScanner() {
            @Override
            public void scan(JCTree t) {
                seen[0] |= t instanceof JCMethodInvocation || t instanceof JCNewClass || t instanceof JCAssign || t instanceof JCAssignOp
                        || t instanceof JCUnary u && u.getTag().isIncOrDecUnaryOp() || t instanceof JCArrayAccess || t instanceof JCTypeCast
                        || t instanceof JCExpression && TreeInfo.symbol(t) instanceof VarSymbol v && v.isStatic() && v.getConstValue() == null;
                super.scan(t);
            }
        }.scan(value);
        return !seen[0];
    }

    String unary(JCUnary u) {
        return switch (u.getTag()) {
            case NEG -> expr(type(u.type), u, Json.node("Unary", "op", "\"Neg\"", "e", value(u.arg, u.type)));
            case NOT -> expr("\"Bool\"", u, Json.node("Unary", "op", "\"Not\"", "e", value(u.arg, u.type)));
            case COMPL -> expr(type(u.type), u, Json.node("Unary", "op", "\"BitNot\"", "e", value(u.arg, u.type)));
            case POS -> value(u.arg, u.type);
            case PREINC, PREDEC, POSTINC, POSTDEC -> {
                // One more than a character is worked out as an int.
                Type at = u.operator.type.getParameterTypes().head;
                at = at.hasTag(TypeTag.CHAR) ? JavaFrontend.symbols.intType : at;
                foundFirst(u.arg, null);
                boolean post = u.hasTag(JCTree.Tag.POSTINC) || u.hasTag(JCTree.Tag.POSTDEC);
                boolean up = u.hasTag(JCTree.Tag.PREINC) || u.hasTag(JCTree.Tag.POSTINC);
                yield expr(type(u.type), u, Json.node("Update", "target", target(u.arg), "op", up ? "\"Add\"" : "\"Sub\"",
                        "value", literal(1, at, u), "at", type(at), "post", post ? "true" : "false"));
            }
            default -> unsupported(u, "the operator " + u.getTag());
        };
    }

    /** The objects that an assignment changes a part of, where the program can tell that Java finds them first, and once. */
    private final Set<JCTree> foundFirst = Collections.newSetFromMap(new IdentityHashMap<>());

    /** Notes the object that {@code place} is a part of, if finding it or working out {@code value} can do something. */
    private void foundFirst(JCExpression place, JCExpression value) {
        JCExpression bare = TreeInfo.skipParens(place);
        boolean element = bare instanceof JCArrayAccess;
        JCExpression object = bare instanceof JCArrayAccess a ? a.indexed
                : bare instanceof JCFieldAccess f && f.sym instanceof VarSymbol v && !v.isStatic() ? f.selected : null;
        if (object == null) {
            return;
        }
        JCExpression from = TreeInfo.skipParens(object);
        while (from instanceof JCTypeCast c) {
            from = TreeInfo.skipParens(c.expr);
        }
        if (from instanceof JCIdent id && (id.sym.owner.kind != Kind.TYP || TreeInfo.name(id).contentEquals("this"))) {
            // A variable is another object only once the value gives it one: `last.next = last = node`.
            if (!element && value != null && TreeInfo.name(id) != null && gives(value, id.sym)) {
                foundFirst.add(object);
            }
        } else if (acts(from) || !element && value != null && acts(value)) {
            foundFirst.add(object);
        }
    }

    /** Whether the expression gives the variable another value. */
    private static boolean gives(JCExpression value, Symbol variable) {
        boolean[] found = new boolean[1];
        new com.sun.tools.javac.tree.TreeScanner() {
            @Override
            public void visitAssign(JCAssign a) {
                found[0] |= TreeInfo.symbol(a.lhs) == variable;
                super.visitAssign(a);
            }
        }.scan(value);
        return found[0];
    }

    /** Whether working out the expression calls something or changes something. */
    private static boolean acts(JCExpression e) {
        boolean[] found = new boolean[1];
        new com.sun.tools.javac.tree.TreeScanner() {
            @Override
            public void scan(JCTree t) {
                found[0] |= t instanceof JCMethodInvocation || t instanceof JCNewClass || t instanceof JCAssign || t instanceof JCAssignOp
                        || t instanceof JCUnary u && u.getTag().isIncOrDecUnaryOp();
                super.scan(t);
            }
        }.scan(e);
        return found[0];
    }

    /** The object that {@code e} gives, which has to be there. */
    private String object(JCExpression e) {
        String object = needed(value(e), e);
        return foundFirst.contains(e) ? op(e.type, e, "found.first", List.of(object)) : object;
    }

    String compound(JCAssignOp a) {
        foundFirst(a.lhs, a.rhs);
        if (isString(a.lhs.type)) {
            List<String> parts = new ArrayList<>(List.of(value(a.lhs)));
            parts(a.rhs, parts);
            return expr("\"Str\"", a, Json.node("Assign", "target", target(a.lhs), "value",
                    expr("\"Str\"", a, Json.tuple("Concat", Json.list(parts)))));
        }
        List<Type> operands = a.operator.type.getParameterTypes();
        return expr(type(a.type), a, Json.node("Update", "target", target(a.lhs), "op",
                Json.string(OPERATORS.get(a.getTag().noAssignOp())), "value", value(a.rhs, operands.get(1)), "at",
                type(operands.get(0)), "post", "false"));
    }

    /** Whether the variable is what {@code equals} is asked about: an object of the class's own family. */
    private boolean isOther(VarSymbol v) {
        return v.owner instanceof MethodSymbol m && m.owner == self && m.name.contentEquals("equals") && m.params().size() == 1 && !m.isStatic()
                && m.params().head == v;
    }

    String instance(JCInstanceOf i) {
        if (i.expr.type.hasTag(TypeTag.ARRAY) && !JavaFrontend.types.isSubtype(i.expr.type, ((JCTree) i.pattern).type)) {
            // Its elements do not say what it was made for.
            return unsupported(i, "whether an array was made for elements of a narrower kind");
        }
        String e = value(i.expr);
        Type of = i.expr.type;
        if (TreeInfo.symbol(TreeInfo.skipParens(i.expr)) instanceof VarSymbol o && isOther(o) && locals.containsKey(o)) {
            of = self.type;
            e = expr(type(of), i, Json.tuple("Local", Json.string(locals.get(o))));
        }
        Type wanted = ((JCTree) i.pattern).type;
        if (of.hasTag(TypeTag.CLASS) && !wanted.tsym.type.getTypeArguments().isEmpty() && of.tsym.isSubClass(wanted.tsym, JavaFrontend.types)) {
            // `x instanceof Pair<?>`, where it is known which.
            wanted = JavaFrontend.types.asSuper(of, wanted.tsym);
        }
        String tested = tested(wanted);
        if (i.pattern instanceof JCBindingPattern p) {
            if (TreeInfo.skipParens(i.expr) instanceof JCIdent id && id.sym instanceof VarSymbol v && locals.containsKey(v)
                    && (v.flags() & (Flags.FINAL | Flags.EFFECTIVELY_FINAL)) != 0) {
                locals.put(p.var.sym, locals.get(v));
                tests.add(param(p.var.name.toString(), type(p.var.type)));
            } else {
                String name = declare(p.var.sym);
                before.add(stmt(i, Json.node("Let", "name", Json.string(name), "ty", type(p.var.type), "init", "null")));
                e = expr(type(i.expr.type), i, Json.node("Assign", "target",
                        expr(type(p.var.type), i, Json.tuple("Local", Json.string(name))), "value", e));
            }
            return expr("\"Bool\"", i, Json.node("Is", "e", e, "class", tested));
        }
        if (i.pattern instanceof JCRecordPattern r) {
            String on = e;
            if (!(TreeInfo.skipParens(i.expr) instanceof JCIdent id && id.sym instanceof VarSymbol v && locals.containsKey(v))) {
                String name = fresh("subject");
                before.add(stmt(i, Json.node("Let", "name", Json.string(name), "ty", type(i.expr.type), "init", "null")));
                on = expr(type(i.expr.type), i, Json.tuple("Local", Json.string(name)));
                e = expr(type(i.expr.type), i, Json.node("Assign", "target", on, "value", e));
            }
            return parts(r, e, on, i);
        }
        return expr("\"Bool\"", i, Json.node("Is", "e", e, "class", tested));
    }

    /** The type that a value is tested for: {@code Number} stands for all numbers, if the program has none of its own. */
    private String tested(Type t) {
        return t.tsym.getQualifiedName().contentEquals("java.lang.Number")
                && all.reached.created.stream().noneMatch(c -> c.isSubClass(t.tsym, JavaFrontend.types) || c.getQualifiedName().contentEquals(Library.PREFIX + "java.math.BigDecimal"))
                ? Json.tuple("Class", Json.string("Number"), "[]") : type(t);
    }

    /** The tests of a record pattern; its variables become other names of the record's fields, which never change. */
    String parts(JCRecordPattern r, String tested, String on, JCTree at) {
        String all = expr("\"Bool\"", at, Json.node("Is", "e", tested, "class", type(r.type)));
        String record = retyped(on, r.type);
        int i = 0;
        for (RecordComponent c : ((ClassSymbol) r.type.tsym).getRecordComponents()) {
            Type type = JavaFrontend.types.memberType(r.type, c);
            String part = expr(type(type), at, Json.node("Field", "obj", record, "class", Json.string(this.all.name((ClassSymbol) r.type.tsym)),
                    "name", Json.string(c.name.toString())));
            String test = null;
            JCPattern nested = r.nested.get(i++);
            if (nested instanceof JCRecordPattern more) {
                test = parts(more, part, part, at);
            } else if (nested instanceof JCBindingPattern b) {
                if (!JavaFrontend.types.isSubtype(type, b.var.type)) {
                    test = expr("\"Bool\"", at, Json.node("Is", "e", part, "class", type(b.var.type)));
                }
                named.put(b.var.sym, retyped(part, b.var.type));
            }
            if (test != null) {
                all = expr("\"Bool\"", at, Json.node("Logic", "and", "true", "l", all, "r", test));
            }
        }
        return all;
    }

    private static String name(Symbol s) {
        return s == null ? "" : s.name.toString();
    }

    /** What a method is called with; one of the library's, without what goes without saying. */
    List<String> arguments(List<JCExpression> args, Symbol called, Type method, Type varargs, JCTree at) {
        boolean own = called != null && all.classes.containsKey(called.owner);
        List<Type> params = method.getParameterTypes();
        List<String> out = new ArrayList<>();
        int fixed = varargs == null ? params.size() : params.size() - 1;
        for (int i = 0; i < fixed && i < args.size(); i++) {
            JCExpression a = args.get(i);
            if (!own && called != null && all.ours(params.get(i).tsym) && JavaOps.runs((ClassSymbol) called.owner)) {
                out.add(work(a, params.get(i)));
                continue;
            }
            if (asList(a.type, params.get(i))) {
                Set<String> special = special(a.type);
                if (own ? onlyAsks((MethodSymbol) called, i, special) : Collections.disjoint(special, ASKS)) {
                    out.add(items(value(a), a.type, a));
                    continue;
                }
            }
            if (all.asCollection(a.type, params.get(i)) && (own ? onlyAsks((MethodSymbol) called, i, Set.of()) : !name(called).startsWith("unmodifiable"))) {
                out.add(all(value(a), a.type, params.get(i), a));
                continue;
            }
            if (all.elements(a.type, params.get(i)) != null && (!own || all.reached.goesOver(called, i))) {
                out.add(value(a));
                continue;
            }
            if (!own && called instanceof MethodSymbol m && i < m.params().size() && ClassValues.is(m.params().get(i).type)) {
                // The operations that are told of a class know it by its name.
                out.add(value(a));
                continue;
            }
            // What the method takes for what it is: a list of them has them.
            Type taken = called instanceof MethodSymbol m && i < m.params().size() ? JavaFrontend.types.erasure(m.params().get(i).type) : params.get(i);
            boolean told = !own && List.of("java.util.Locale", "java.nio.charset.Charset").contains(String.valueOf(taken.tsym.getQualifiedName()));
            // Only a few languages have capitals of their own for the letters that others have, too.
            boolean cased = called != null && (called.name.contentEquals("toUpperCase") || called.name.contentEquals("toLowerCase"))
                    && TreeInfo.symbol(TreeInfo.skipParens(a)) instanceof VarSymbol v && v.owner.getQualifiedName().contentEquals("java.util.Locale");
            if (told && !cased && !understood(a) && params.get(i).tsym.getSimpleName().contentEquals("Locale")) {
                out.add(unsupported(a, "the ways of a language that is not known here"));
            } else if (!told || !understood(a)) {
                out.add(value(args.get(i), params.get(i)));
            }
        }
        if (varargs != null) {
            List<String> rest = new ArrayList<>();
            for (int i = fixed; i < args.size(); i++) {
                rest.add(value(args.get(i), varargs));
            }
            out.add(expr(Json.tuple("Array", type(varargs)), at, Json.tuple("Items", Json.list(rest))));
        }
        return out;
    }

    /** The type arguments of a call of a generic method, found by matching its declared type with the call's: `Null` for a `?`. */
    List<String> typeArguments(MethodSymbol m, Type instance) {
        Map<Symbol, Type> found = new HashMap<>();
        List<Type> declared = m.type.getParameterTypes();
        List<Type> given = instance.getParameterTypes();
        for (int i = 0; i < declared.size() && i < given.size(); i++) {
            match(declared.get(i), given.get(i), found);
        }
        match(m.type.getReturnType(), instance.getReturnType(), found);
        List<String> out = new ArrayList<>();
        for (Type v : m.type.getTypeArguments()) {
            Type t = found.get(v.tsym);
            Type above = v.getUpperBound();
            if (t == null && above != null && above.hasTag(TypeTag.CLASS) && !above.isCompound() && above.getTypeArguments().isEmpty()) {
                // Only the method's own code names it: it can be whatever it extends.
                t = above;
            }
            // What a `?` stands for is known better where the call is specialized.
            out.add(t == null ? "\"Any\"" : t instanceof CapturedType c && c.wildcard.isUnbound() && above.tsym == JavaFrontend.symbols.objectType.tsym ? "\"Null\"" : type(t));
        }
        return out;
    }

    private void match(Type declared, Type given, Map<Symbol, Type> found) {
        if (declared == null || given == null) {
            return;
        }
        if (declared.hasTag(TypeTag.TYPEVAR)) {
            if (!given.hasTag(TypeTag.BOT) && !given.isPrimitive()) {
                found.putIfAbsent(declared.tsym, given);
            }
            return;
        }
        if (declared.hasTag(TypeTag.ARRAY) && given.hasTag(TypeTag.ARRAY)) {
            match(((ArrayType) declared).elemtype, ((ArrayType) given).elemtype, found);
            return;
        }
        if (declared.hasTag(TypeTag.WILDCARD)) {
            Type inner = ((WildcardType) declared).type;
            match(inner, given.hasTag(TypeTag.WILDCARD) ? ((WildcardType) given).type : given, found);
            return;
        }
        if (declared.hasTag(TypeTag.CLASS) && given.hasTag(TypeTag.CLASS)) {
            Type same = JavaFrontend.types.asSuper(given, declared.tsym);
            List<Type> a = declared.getTypeArguments();
            List<Type> b = (same == null ? given : same).getTypeArguments();
            for (int i = 0; i < a.size() && i < b.size(); i++) {
                match(a.get(i), b.get(i), found);
            }
        }
    }

    boolean printer(JCTree e) {
        return e instanceof JCFieldAccess s && (s.name.contentEquals("out") || s.name.contentEquals("err"))
                && s.sym != null && s.sym.owner.getQualifiedName().contentEquals("java.lang.System");
    }

    String call(JCMethodInvocation m) {
        JCExpression meth = TreeInfo.skipParens(m.meth);
        if (!(TreeInfo.symbol(meth) instanceof MethodSymbol sym)) {
            return unsupported(m, "a class that is missing");
        }
        JCExpression site = meth instanceof JCFieldAccess s ? s.selected : null;
        if (site != null && printer(site)) {
            String stream = ((JCFieldAccess) site).name.toString();
            String name = sym.name.toString();
            List<String> args = new ArrayList<>();
            if (name.equals("printf") || name.equals("format")) {
                m.args.stream().filter(a -> !understood(a)).forEach(a -> args.add(value(a)));
                return op("\"Void\"", m, stream + ".printf", args);
            }
            m.args.forEach(a -> args.add(isChars(a.type) ? op("\"Str\"", m, "text", List.of(value(a))) : value(a)));
            return op("\"Void\"", m, stream + "." + name, args);
        }
        if (sym.name.contentEquals("getName") && isThread(sym.owner.type) && site != null && TreeInfo.skipParens(site) instanceof JCMethodInvocation c
                && TreeInfo.name(c.meth).contentEquals("currentThread")) {
            return op("\"Str\"", m, "thread.name", List.of());
        }
        if (sym.name.contentEquals("availableProcessors") && site != null && TreeInfo.skipParens(site) instanceof JCMethodInvocation c
                && TreeInfo.name(c.meth).contentEquals("getRuntime")) {
            return op("\"I32\"", m, "sys.cores", List.of());
        }
        if (sym.name.contentEquals("interrupt") && isThread(sym.owner.type) && site != null && TreeInfo.skipParens(site) instanceof JCMethodInvocation c
                && TreeInfo.name(c.meth).contentEquals("currentThread")) {
            // It asks itself to stop where it stops already.
            return op("\"Void\"", m, "thread.go_on", List.of());
        }
        if (site != null && !m.args.isEmpty() && JavaOps.operation(sym) instanceof String waits && Set.of("pool.wait", "thread.join").contains(waits)) {
            // All of them end some time.
            return op(m.type, m, waits, List.of(value(site)));
        }
        String owner = sym.owner.getQualifiedName().toString();
        if (owner.equals("library.java.util.ListWalk") && sym.name.contentEquals("of")
                && sym.type.getParameterTypes().head.tsym.getQualifiedName().contentEquals("java.lang.Iterable")
                && !all.ours(sym.type.getParameterTypes().head.tsym)) {
            // Without a class of its own to go over, the program goes over collections.
            TreeInfo.setSymbol(m.meth, ofCollection(sym));
            return call(m);
        }
        if (owner.equals("library.java.util.ListWalk") && sym.name.contentEquals("walk")
                && sym.type.getParameterTypes().head.tsym.getQualifiedName().contentEquals("java.util.Collection")) {
            return op(m.type, m, "iter", List.of(needed(value(m.args.head), m.args.head)));
        }
        if (owner.equals("library.java.util.ListWalk") && sym.name.contentEquals("rest")
                && sym.type.getParameterTypes().head.tsym.getQualifiedName().contentEquals("java.util.ListIterator")) {
            return op(m.type, m, "iter.for_each", List.of(value(m.args.head), value(m.args.last())));
        }
        if (owner.equals("library.java.lang.Texts") && sym.name.contentEquals("fixed")) {
            String none = literal("", JavaFrontend.symbols.stringType, m);
            String unsaid = expr(type(JavaFrontend.symbols.intType), m, "\"Null\"");
            return op(m.type, m, "text.laid_out", List.of(value(m.args.head), none, none, none, unsaid, value(m.args.last()),
                    literal("f", JavaFrontend.symbols.stringType, m)));
        }
        if (owner.equals("library.java.util.ListWalk") && sym.name.contentEquals("removed")) {
            return marker(m, m.type, "a removal through an iterator that is handed on");
        }
        if (owner.equals("java.text.Normalizer") && sym.name.contentEquals("normalize") && TreeInfo.symbol(m.args.last()) instanceof VarSymbol form
                && form.isStatic()) {
            String text = needed(value(m.args.head), m.args.head);
            return op(m.type, m, "str.normalized", List.of(isString(m.args.head.type) ? text : op("\"Str\"", m, "text", List.of(text)),
                    literal(form.name.toString().toLowerCase(Locale.ROOT), JavaFrontend.symbols.stringType, m)));
        }
        if (owner.equals("java.lang.reflect.Array") && sym.name.contentEquals("getLength")) {
            return op(m.type, m, "array.len", List.of(needed(value(m.args.head), m.args.head)));
        }
        if (putsCharacter(m)) {
            before.add(putCharacter(m));
            return literal(1, m.type, m);
        }
        if (isNewInstance(m)) {
            String size = value(m.args.get(1), JavaFrontend.symbols.intType);
            if (m.args.head instanceof JCMethodInvocation part && TreeInfo.name(part.meth).contentEquals("getComponentType")
                    && part.meth instanceof JCFieldAccess of && TreeInfo.skipParens(of.selected) instanceof JCMethodInvocation asked
                    && TreeInfo.name(asked.meth).contentEquals("getClass") && asked.meth instanceof JCFieldAccess on) {
                // `Array.newInstance(items.getClass().getComponentType(), n)`: one like that.
                return on.selected.type.hasTag(TypeTag.ARRAY) ? expr(type(on.selected.type), m, Json.tuple("NewArray", Json.list(List.of(size))))
                        : op(m.type, m, "array.like", List.of(value(on.selected), size));
            }
            if (quiet(m.args.head)) {
                // What it is kept as says what it holds.
                return expr("{\"Array\":\"Any\"}", m, Json.tuple("NewArray", Json.list(List.of(size))));
            }
        }
        boolean built = site != null && site.type.tsym != null && !all.ours(site.type.tsym) && Set.of("java.lang.StringBuilder", "java.lang.StringBuffer")
                .contains(site.type.tsym.getQualifiedName().toString());
        if (sym.name.contentEquals("getChars") && site != null && (built || isString(site.type))
                && TreeInfo.skipParens(m.args.head) instanceof JCExpression from && LibraryCalls.steady(from)) {
            // The same as copying from the text's characters.
            Type number = JavaFrontend.symbols.intType;
            JCExpression end = m.args.get(1);
            String text = needed(value(site), site);
            String chars = op("{\"Array\":\"Char\"}", m, "str.chars", List.of(built ? op("\"Str\"", m, "text", List.of(text)) : text));
            String count = expr("\"I32\"", m, Json.node("Binary", "op", "\"Sub\"", "l", value(end, number), "r", value(from, number)));
            return op("\"Void\"", m, "array.copy", List.of(chars, value(from, number), value(m.args.get(2)), value(m.args.get(3), number), count));
        }
        if (owner.equals("java.util.Map") && sym.name.contentEquals("ofEntries") && m.args.stream().allMatch(ClassLowering::isEntry)) {
            List<String> args = new ArrayList<>();
            for (JCExpression a : m.args) {
                JCMethodInvocation entry = (JCMethodInvocation) TreeInfo.skipParens(a);
                args.addAll(arguments(entry.args, TreeInfo.symbol(entry.meth), entry.meth.type, null, entry));
            }
            return op(m.type, m, "map.of", args);
        }
        if (owner.equals("java.util.Collections") && sym.name.contentEquals("newSetFromMap")) {
            String made = TreeInfo.skipParens(m.args.head) instanceof JCNewClass n && n.def == null ? value(n) : "";
            for (String kind : List.of("hash", "linked", "tree", "identity")) {
                if (made.contains(",\"k\":{\"Op\":[\"map.new_" + kind + "\",[]]}")) {
                    return op(m.type, m, "set.new_" + kind, List.of());
                }
            }
        }
        if (site != null && TreeInfo.skipParens(site) instanceof JCMethodInvocation turned && turned.args.isEmpty()
                && turned.meth instanceof JCFieldAccess of && of.name.contentEquals("descendingMap") && !all.ours(of.sym.owner)
                && Set.of("entrySet", "keySet", "values").contains(sym.name.toString())) {
            // The map from its last key to its first, for who walks it.
            Type part = m.type.getTypeArguments().head;
            String kind = sym.name.contentEquals("values") ? "List" : "Set";
            String things = op(Json.tuple(kind, type(part)), m, JavaOps.operation(sym), List.of(needed(value(of.selected), of.selected)));
            return op(Json.tuple("List", type(part)), m, "list.reversed", List.of(things));
        }
        boolean isSuper = site != null && TreeInfo.name(site) != null && TreeInfo.name(site).contentEquals("super");
        boolean first = sym.name.contentEquals("next");
        if ((first || sym.name.contentEquals("hasNext")) && m.args.isEmpty() && site instanceof JCMethodInvocation walk && walk.args.isEmpty()
                && walk.meth instanceof JCFieldAccess of && "iter".equals(JavaOps.operation((MethodSymbol) of.sym))) {
            if (!first) {
                String none = op("\"Bool\"", m, "is_empty", List.of(needed(value(of.selected), of.selected)));
                return expr("\"Bool\"", m, Json.node("Unary", "op", "\"Not\"", "e", none));
            }
            // `things.iterator().next()`: the first, which has to be there.
            String things = op(Json.tuple("Stream", type(m.type)), m, "stream", List.of(needed(value(of.selected), of.selected)));
            return op(m.type, m, "opt.need", List.of(op(Json.tuple("Opt", type(m.type)), m, "stream.first", List.of(things))));
        }
        if (site != null && JavaOps.isTool(site.type)) {
            return tool(m, sym, site);
        }
        if (site != null && sym.name.contentEquals("getResourceAsStream") && !all.ours(sym.owner)) {
            JavaFrontend.asks = true;
            String asked = value(m.args.head);
            if (m.args.head.type.constValue() instanceof String s && !s.startsWith("/") && sym.owner.name.contentEquals("Class")) {
                // A name without a slash is one next to the class.
                String place = "/" + self.packge().getQualifiedName().toString().replace('.', '/') + "/" + s;
                asked = literal(place, JavaFrontend.symbols.stringType, m);
            }
            return op("\"Str\"", m, "resource", List.of(asked));
        }
        if (sym.owner.getQualifiedName().contentEquals("java.nio.file.Files") && file(m, sym) instanceof String done) {
            return done;
        }
        if (sym.owner.getQualifiedName().contentEquals("java.util.stream.StreamSupport") && sym.name.contentEquals("stream") && m.args.size() == 2) {
            return streamed(m, TreeInfo.skipParens(m.args.head), m.type);
        }
        if (sym.owner.getQualifiedName().contentEquals("java.util.Spliterators") && sym.name.toString().startsWith("spliterator")
                && isIterator(m.args.head.type)) {
            return value(m.args.head, iterator(m.type));
        }
        String receiver = sym.isStatic() ? null
                : site == null ? receiver((ClassSymbol) sym.owner, m) : isSuper ? self(m) : needed(value(site), site);
        ClassSymbol around = self;
        while (site == null && !around.isSubClass(sym.owner, JavaFrontend.types) && Lowering.enclosingClass(around) instanceof ClassSymbol k) {
            around = k;
        }
        Type siteType = sym.isStatic() ? null : site == null || isSuper ? around.type : site.type;
        return invoke(m, sym, meth.type, receiver, siteType, site, arguments(m.args, sym, meth.type, m.varargsElement, m),
                m.args, m.type, isSuper);
    }

    /** What writes a file, by how it is to be opened, and what makes a new directory; or null for anything else. */
    private String file(JCMethodInvocation m, MethodSymbol sym) {
        String name = sym.name.toString();
        if (m.args.size() == 2 && Set.of("exists", "notExists", "isDirectory", "isRegularFile").contains(name)
                && TreeInfo.symbol(TreeInfo.skipParens(m.args.get(1))) instanceof VarSymbol v && v.name.contentEquals("NOFOLLOW_LINKS")) {
            String how = name.equals("isDirectory") ? "_dir" : name.equals("isRegularFile") ? "_file" : "";
            String there = op("\"Bool\"", m, "fs.itself" + how, List.of(value(m.args.head)));
            return name.equals("notExists") ? expr("\"Bool\"", m, Json.node("Unary", "op", "\"Not\"", "e", there)) : there;
        }
        if (name.equals("notExists") && m.args.size() == 1) {
            return expr("\"Bool\"", m, Json.node("Unary", "op", "\"Not\"", "e", op("\"Bool\"", m, "fs.exists", List.of(value(m.args.head)))));
        }
        if (name.equals("createTempDirectory") && m.args.size() == 1 && isString(m.args.head.type)) {
            String directory = fresh("directory");
            String made = expr(type(m.type), m, Json.tuple("Local", Json.string(directory)));
            before.add(stmt(m, Json.node("Let", "name", Json.string(directory), "ty", type(m.type), "init",
                    op(m.type, m, "path.temp", List.of(value(m.args.head))))));
            before.add(stmt(m, Json.tuple("Expr", op(m.type, m, "fs.create_dir", List.of(made)))));
            return made;
        }
        if (name.equals("createTempFile") && m.args.size() == 2 && isString(m.args.head.type)) {
            String file = fresh("file");
            String made = expr(type(m.type), m, Json.tuple("Local", Json.string(file)));
            String end = m.args.get(1).type.hasTag(TypeTag.BOT) ? literal(".tmp", JavaFrontend.symbols.stringType, m) : value(m.args.get(1));
            before.add(stmt(m, Json.node("Let", "name", Json.string(file), "ty", type(m.type), "init",
                    op(m.type, m, "path.temp", List.of(value(m.args.head), end)))));
            before.add(stmt(m, Json.tuple("Expr", op(m.type, m, "fs.write_text", List.of(made, literal("", JavaFrontend.symbols.stringType, m))))));
            return made;
        }
        if (!name.equals("write") && !name.equals("writeString")) {
            return null;
        }
        List<JCExpression> rest = m.args.subList(2, m.args.size());
        Set<String> how = new HashSet<>();
        for (JCExpression e : rest) {
            Symbol option = TreeInfo.symbol(TreeInfo.skipParens(e));
            if (option instanceof VarSymbol v && v.owner.getQualifiedName().contentEquals("java.nio.file.StandardOpenOption")) {
                how.add(v.name.toString());
            } else if (!understood(e)) {
                return unsupported(m, "a file that is opened in a way which is not named");
            }
        }
        boolean appended = how.remove("APPEND");
        boolean made = how.remove("CREATE") || !appended && how.isEmpty();
        how.remove("WRITE");
        if (!made && !appended || how.remove("TRUNCATE_EXISTING") && appended || !how.isEmpty()) {
            return unsupported(m, "a file that is opened to " + how);
        }
        String what = !m.args.get(1).type.hasTag(TypeTag.ARRAY) ? name.equals("write") ? "lines" : "text" : "bytes";
        List<String> args = new ArrayList<>(List.of(value(m.args.head), value(m.args.get(1))));
        if (appended) {
            args.add(expr("\"Bool\"", m, Json.tuple("Bool", made ? "true" : "false")));
        }
        return op(m.type, m, (appended ? "fs.append_" : "fs.write_") + what, args);
    }

    private static boolean utf8(JCExpression charset) {
        String name = charset.toString().replaceAll("[\"\\s]", "");
        return name.matches("(.*\\.)?(UTF_8|US_ASCII|defaultCharset\\(\\))|(?i:utf-?8|us-ascii)");
    }

    private static boolean isIterator(Type t) {
        return JavaFrontend.types.asSuper(t, JavaFrontend.elements.getTypeElement("java.util.Iterator")) != null;
    }

    /** A {@code Spliterator} only leads from an iterator to a stream: it is that iterator. */
    private static Type iterator(Type spliterator) {
        return new ClassType(Type.noType, spliterator.getTypeArguments(), JavaFrontend.elements.getTypeElement("java.util.Iterator"));
    }

    /** The stream of what a {@code Spliterator} gives. */
    private String streamed(JCTree at, JCExpression parts, Type result) {
        JCExpression from = parts;
        Type iterator = iterator(parts.type);
        if (parts instanceof JCMethodInvocation m && m.meth instanceof JCFieldAccess of && of.name.contentEquals("spliterator") && m.args.isEmpty()) {
            if (all.ours(of.selected.type.tsym)) {
                MethodSymbol own = inherited(of.selected.type, "iterator");
                Type gives = JavaFrontend.types.memberType(of.selected.type, own).getReturnType();
                return taken(at, invoke(at, own, own.type, needed(value(of.selected), of.selected), of.selected.type, null, List.of(), null,
                        gives, false), gives, result);
            }
            return op(result, at, "stream", List.of(needed(value(of.selected), of.selected)));
        }
        if (parts instanceof JCMethodInvocation m && m.meth instanceof JCIdent of && of.name.contentEquals("spliterator") && m.args.isEmpty()
                && self.isSubClass(of.sym.owner, JavaFrontend.types)) {
            MethodSymbol own = inherited(self.type, "iterator");
            Type gives = JavaFrontend.types.memberType(self.type, own).getReturnType();
            return taken(at, invoke(at, own, own.type, self(at), self.type, null, List.of(), null, gives, false), gives, result);
        }
        if (parts instanceof JCMethodInvocation m && m.args.size() >= 2 && isIterator(m.args.head.type)
                && TreeInfo.name(m.meth).toString().startsWith("spliterator")) {
            from = m.args.head;
            iterator = JavaFrontend.types.asSuper(from.type, JavaFrontend.elements.getTypeElement("java.util.Iterator"));
        }
        return taken(at, value(from), iterator, result);
    }

    /** The stream of what the iterator gives. */
    private String taken(JCTree at, String from, Type iterator, Type result) {
        Type element = result.getTypeArguments().head;
        String it = fresh("iterator");
        String local = expr(type(iterator), at, Json.tuple("Local", Json.string(it)));
        String more = invoke(at, member(iterator.tsym, "hasNext"), member(iterator.tsym, "hasNext").type, local, iterator, null,
                List.of(), null, JavaFrontend.symbols.booleanType, false);
        String next = invoke(at, member(iterator.tsym, "next"), member(iterator.tsym, "next").type, local, iterator, null,
                List.of(), null, element, false);
        before.add(stmt(at, Json.node("Let", "name", Json.string(it), "ty", type(iterator), "init", from)));
        return op(result, at, "stream.until_none", List.of(expr(Json.tuple("Fn", "[]", type(element)), at, Json.node("Lambda", "params", "[]",
                "body", Json.list(List.of(stmt(at, Json.tuple("Return", expr(type(element), at, Json.node("Cond", "c", more, "t", next, "e",
                        expr("\"Null\"", at, "\"Null\"")))))))))));
    }

    /** The one name of an encoding that has several, or null. */
    private static String encoding(String name) {
        try {
            return java.nio.charset.Charset.forName(name).name();
        } catch (IllegalArgumentException e) {
            return null;
        }
    }

    /** The name of the language that the constant of {@code Locale} stands for, or null. */
    private static String locale(String constant) {
        try {
            return Locale.class.getField(constant).get(null) instanceof Locale l ? l.toString() : null;
        } catch (ReflectiveOperationException e) {
            return null;
        }
    }

    /** Whether the argument only says what is always so: that text is UTF-8, or no language's in particular. */
    static boolean understood(JCExpression e) {
        Symbol named = TreeInfo.symbol(TreeInfo.skipParens(e));
        if (e.type != null && e.type.tsym != null && e.type.tsym.getQualifiedName().contentEquals("java.util.Locale")) {
            // A variable has one of those that the program names.
            return named instanceof VarSymbol v && v.owner.getQualifiedName().contentEquals("java.util.Locale")
                    ? JavaFrontend.PLAIN.contains(v.name.toString()) : !JavaFrontend.foreign;
        }
        return named instanceof VarSymbol v && v.isStatic()
                && (v.owner.getQualifiedName() + "." + v.name).equals("java.nio.charset.StandardCharsets.UTF_8");
    }

    /** The stream of numbers from a {@code Random}: how many, if that is said, and between which two. */
    private String numbers(JCTree at, String name, String random, JCExpression site, List<String> args, List<JCExpression> given, Type result) {
        List<String> each = new ArrayList<>(List.of(once(random, site, site.type)));
        int bounds = args.size() - args.size() % 2;
        for (int i = args.size() - bounds; i < args.size(); i++) {
            each.add(once(args.get(i), given.get(i), JavaFrontend.symbols.intType));
        }
        Type number = name.equals("ints") ? JavaFrontend.symbols.intType : JavaFrontend.symbols.doubleType;
        String next = op(number, at, name.equals("doubles") ? "rand.next_f64" : bounds == 0 ? "rand.next_i32" : "rand.between", each);
        String make = expr(Json.tuple("Fn", "[]", type(number)), at, Json.node("Lambda", "params", "[]", "body",
                Json.list(List.of(stmt(at, Json.tuple("Return", next))))));
        String all = op(result, at, "stream.generate", List.of(make));
        return args.size() == bounds ? all : op(result, at, "stream.limit", List.of(all, args.getFirst()));
    }

    /** Why the method finds nothing, if it looks for a box of one type among those of another: no {@code Integer} is equal to a {@code Long}. */
    private static String amongOthers(MethodSymbol sym, Type siteType, List<JCExpression> given) {
        String name = sym.name.toString();
        if (given.isEmpty() || !Set.of("get", "getOrDefault", "containsKey", "containsValue", "contains", "remove", "indexOf", "lastIndexOf").contains(name)
                || sym.params().head == null || sym.params().head.type.tsym != JavaFrontend.symbols.objectType.tsym) {
            return null;
        }
        Type library = JavaFrontend.types.asSuper(siteType, sym.owner);
        List<Type> of = library == null ? List.of() : library.getTypeArguments();
        if (of.isEmpty()) {
            return null;
        }
        Type held = JavaFrontend.types.unboxedType(name.equals("containsValue") ? of.getLast() : of.getFirst());
        Type wanted = JavaFrontend.types.unboxedTypeOrType(given.getFirst().type);
        return !held.isPrimitive() || !wanted.isPrimitive() || held.getTag() == wanted.getTag() ? null
                : "a look for " + JavaFrontend.types.boxedClass(wanted).name + " among " + JavaFrontend.types.boxedClass(held).name + ", which Java never finds";
    }

    String invoke(JCTree at, MethodSymbol wanted, Type instance, String receiver, Type siteType, JCExpression site,
            List<String> args, List<JCExpression> given, Type result, boolean direct) {
        // `super.clone()` is not that of the class itself.
        MethodSymbol sym = receiver == null || siteType == null ? wanted
                : all.own(wanted, direct ? JavaFrontend.types.supertype(siteType) : siteType);
        String name = sym.name.toString();
        if (receiver != null && siteType != null && !all.ours(sym.owner) && sym.owner != JavaFrontend.symbols.objectType.tsym && all.collected(siteType) != null) {
            if (ASKS.contains(name)) {
                Type library = JavaFrontend.types.asSuper(siteType, sym.owner);
                receiver = all(receiver, siteType, library, site == null ? at : site);
                siteType = library;
            }
        }
        if (name.equals("equals") && receiver != null && siteType != null && given != null) {
            // A list of the program's own and one of the library's are equal if they have the same in them.
            Type other = given.getFirst().type;
            Type mine = kept(siteType);
            Type its = kept(other);
            boolean ofBase = sym.owner.getQualifiedName().toString().startsWith(Library.PREFIX);
            if (mine != null && its == null && ofBase && isKept(other)) {
                return op("\"Bool\"", at, "equals", List.of(all(receiver, siteType, mine, site == null ? at : site), args.getFirst()));
            }
            if (mine == null && its != null && isKept(siteType)) {
                return op("\"Bool\"", at, "equals", List.of(receiver, all(args.getFirst(), other, its, given.getFirst())));
            }
        }
        String among = receiver == null || siteType == null || given == null ? null : amongOthers(sym, siteType, given);
        if (among != null) {
            return unsupported(at, result, among);
        }
        ClassSymbol owner = (ClassSymbol) sym.owner;
        if (owner.getQualifiedName().contentEquals(Library.PREFIX + "java.util.AbstractList") && (name.equals("subList") || name.equals("listIterator"))
                && siteType != null && !frozen(siteType)) {
            return unsupported(at, result, "a part of a list of the program's own, which can be changed through it");
        }
        if (receiver != null && siteType != null && all.ours(siteType.tsym) && isForked(owner.type) && args.isEmpty()
                && List.of("fork", "join", "invoke", "get", "getRawResult").contains(name)) {
            String what = name.equals("fork") || name.equals("invoke") ? name : "join";
            return op(name.equals("fork") ? "\"Void\"" : type(result), at, "fork." + what, List.of(receiver, computing(siteType, at)));
        }
        if (isForked(owner.type) && name.equals("invokeAll") && args.size() == 2
                || owner.getQualifiedName().contentEquals("java.util.concurrent.ForkJoinPool") && name.equals("invoke")) {
            List<String> work = new ArrayList<>();
            for (int i = 0; i < args.size() && given != null; i++) {
                Type of = given.get(i).type;
                if (all.ours(of.tsym)) {
                    work.add(args.get(i));
                    work.add(computing(of, at));
                }
            }
            if (work.size() == 2 * args.size()) {
                return op(result, at, name.equals("invoke") ? "fork.invoke" : "fork.both", work);
            }
        }
        if (receiver != null && siteType != null && all.ours(siteType.tsym) && isThread(owner.type) && args.isEmpty()
                && (name.equals("start") || name.equals("join"))) {
            return op(result, at, "thread." + name, name.equals("join") ? List.of(receiver) : List.of(receiver, running(siteType, at)));
        }
        if (receiver != null && siteType != null && all.ours(siteType.tsym) && !all.ours(owner) && JavaOps.functional(owner.type) != null) {
            Type function = JavaFrontend.types.asSuper(siteType, owner);
            if (sym == JavaFrontend.types.findDescriptorSymbol(owner)) {
                return left(at, sym, siteType, receiver, args, result);
            }
            receiver = asFunction(receiver, siteType, function, site == null ? at : site);
            siteType = function;
        }
        if (name.equals("equals") && ClassValues.is(siteType) && site != null && given != null && ClassValues.is(given.getFirst().type)) {
            boolean kept = !ClassValues.direct(site) || !ClassValues.direct(given.getFirst());
            return expr("\"Bool\"", at, Json.node("Binary", "op", "\"Eq\"", "l", kept ? value(site, site.type) : receiver,
                    "r", kept ? value(given.getFirst(), given.getFirst().type) : value(given.getFirst())));
        }
        if (receiver != null && name.equals("getClass") && args.isEmpty()) {
            return op("\"Any\"", at, "class_of", List.of(receiver));
        }
        if (name.equals("clone") && siteType != null && siteType.hasTag(TypeTag.ARRAY)) {
            return op(siteType, at, "array.clone", List.of(receiver));
        }
        if (name.equals("clone") && args.isEmpty() && owner.type.tsym == JavaFrontend.symbols.objectType.tsym && siteType != null
                && siteType.tsym instanceof ClassSymbol c && all.classes.containsKey(c) && copied(c)) {
            return expr(type(siteType), at, Json.node("Call", "class", Json.string(all.name(c)), "on", type(siteType), "method",
                    "\"<copy>\"", "recv", receiver, "args", "[]", "direct", "false", "targs", "[]"));
        }
        if (name.equals("valueOf") && owner.getQualifiedName().contentEquals("java.lang.Enum") && given.size() == 2
                && given.getFirst() instanceof JCFieldAccess of && of.name.contentEquals("class")) {
            return op(result, at, "enum.value_of", demanded("enum.value_of", args.subList(1, 2), given.subList(1, 2), 0));
        }
        if (owner.getQualifiedName().contentEquals("java.util.Arrays") && name.equals("stream") && args.size() == 3) {
            Type part = ((ArrayType) given.getFirst().type).elemtype;
            return op(result, at, "stream", List.of(op(Json.tuple("List", type(part)), at, "list.sub", args)));
        }
        if (owner.getQualifiedName().contentEquals("java.util.Objects") && name.startsWith("requireNonNullElse")) {
            Type kept = given.getFirst().type.hasTag(TypeTag.BOT) ? result : given.getFirst().type;
            return op(result, at, name.endsWith("Get") ? "opt.or_else_get" : "opt.or_else", List.of(op(Json.tuple("Opt", type(kept)), at, "opt.of_nullable", args.subList(0, 1)), args.get(1)));
        }
        if (owner.getQualifiedName().contentEquals("java.util.Objects") && name.equals("toString") && args.size() == 2
                && TreeInfo.skipParens(given.getFirst()) instanceof JCIdent) {
            return expr(type(result), at, Json.node("Cond", "c", op("\"Bool\"", at, "is_null", args.subList(0, 1)), "t", args.get(1), "e",
                    op(result, at, "text", args.subList(0, 1))));
        }
        if (name.equals("clone") && args.isEmpty() && siteType != null) {
            String copy = switch (siteType.tsym.getQualifiedName().toString()) {
                case "java.util.ArrayList", "java.util.Vector", "java.util.Stack" -> "list.copy";
                case "java.util.ArrayDeque", "java.util.LinkedList" -> "deque.copy";
                case "java.util.HashSet" -> "set.copy_hash";
                case "java.util.LinkedHashSet" -> "set.copy_linked";
                case "java.util.TreeSet", "java.util.EnumSet" -> "set.copy_tree";
                case "java.util.HashMap" -> "map.copy_hash";
                case "java.util.LinkedHashMap" -> "map.copy_linked";
                case "java.util.TreeMap" -> "map.copy_tree";
                default -> null;
            };
            if (copy != null) {
                return op(siteType, at, copy, List.of(receiver));
            }
        }
        if (owner.getQualifiedName().contentEquals("java.util.Collections") && name.equals("emptyIterator")) {
            return op(result, at, "iter", List.of(op(Json.tuple("List", type(result.getTypeArguments().head)), at, "list.of", List.of())));
        }
        if (owner.getQualifiedName().contentEquals("java.util.Collections") && name.equals("shuffle") && args.size() == 1) {
            return op(result, at, "list.shuffle", List.of(args.getFirst(), op("\"Random\"", at, "rand.new", List.of())));
        }
        if (owner.getQualifiedName().contentEquals("java.util.Random") && (name.equals("ints") || name.equals("doubles") && args.size() < 2)) {
            return numbers(at, name, receiver, site, args, given, result);
        }
        if (owner.getQualifiedName().contentEquals("java.lang.Math") && name.equals("random")) {
            return op(result, at, "rand.next_f64", List.of(op("\"Random\"", at, "rand.new", List.of())));
        }
        if (name.equals("valueOf") || name.equals("copyValueOf")) {
            if (owner.type.tsym == JavaFrontend.symbols.stringType.tsym && args.size() == 3) {
                return op(result, at, "str.from_range", args);
            }
        }
        if (receiver != null && backwards(name) && args.isEmpty()) {
            // The keys from the last to the first, for who walks them.
            String keys = name.equals("descendingKeySet") ? op(Json.tuple("Set", type(result.getTypeArguments().head)), at, "map.keys",
                    List.of(receiver)) : receiver;
            return op(Json.tuple("List", type(result.getTypeArguments().head)), at, "list.reversed", List.of(keys));
        }
        if (receiver != null && name.equals("descendingIterator") && JavaFrontend.types.asSuper(owner.type, JavaFrontend.elements.getTypeElement("java.util.NavigableSet")) != null) {
            return op(result, at, "iter", List.of(op(Json.tuple("List", type(result.getTypeArguments().head)), at, "list.reversed", List.of(receiver))));
        }
        if (receiver != null && (name.equals("keys") || name.equals("elements")) && args.isEmpty()
                && result.tsym.getQualifiedName().contentEquals("java.util.Enumeration") && !owner.getQualifiedName().contentEquals("java.util.Vector")) {
            String each = type(result.getTypeArguments().head);
            return op(result, at, "iter", List.of(name.equals("keys") ? op(Json.tuple("Set", each), at, "map.keys", List.of(receiver))
                    : op(Json.tuple("List", each), at, "map.values", List.of(receiver))));
        }
        if (owner.getQualifiedName().contentEquals("java.util.Vector") && (name.equals("insertElementAt") || name.equals("setElementAt"))
                && given != null && quiet(given.get(1))) {
            return op("\"Void\"", at, name.equals("setElementAt") ? "list.set" : "list.insert", List.of(receiver, args.get(1), args.get(0)));
        }
        if (owner.getQualifiedName().contentEquals("java.nio.charset.Charset") && sym.isStatic()) {
            Object asked = name.equals("defaultCharset") ? "UTF-8" : name.equals("forName") ? given.getFirst().type.constValue() : null;
            if (asked instanceof String s && encoding(s) instanceof String known) {
                return literal(known, JavaFrontend.symbols.stringType, at);
            }
            if (name.equals("isSupported") && given.getFirst().type.constValue() instanceof String s) {
                return expr("\"Bool\"", at, Json.tuple("Bool", String.valueOf(encoding(s) != null)));
            }
        }
        if (owner.getQualifiedName().contentEquals("java.util.Locale") && name.equals("getDefault")) {
            // All that is written is written like this.
            return literal("en_US", JavaFrontend.symbols.stringType, at);
        }
        if (owner.getQualifiedName().contentEquals("java.lang.Class") && name.equals("cast") && site != null
                && TreeInfo.skipParens(site) instanceof JCIdent) {
            return cast(args.getFirst(), type(result), at);
        }
        if (name.equals("getDeclaringClass") && owner.getQualifiedName().contentEquals("java.lang.Enum")) {
            return op("\"Any\"", at, "class_of", List.of(receiver));
        }
        if (owner.getQualifiedName().contentEquals("java.lang.Class")) {
            String said = site == null ? null : nameOf(TreeInfo.skipParens(site), name);
            if (said != null) {
                return expr("\"Str\"", at, Json.tuple("Str", Json.string(said)));
            }
            if ((name.equals("getSimpleName") || name.equals("getName")) && (site == null || ClassValues.direct(site))) {
                return op("\"Str\"", at, name.equals("getName") ? "class.full_name" : "class.name", List.of(receiver));
            }
            if (name.equals("isEnum") && site instanceof JCMethodInvocation c && TreeInfo.name(c.meth).contentEquals("getDeclaringClass")) {
                return expr("\"Bool\"", at, Json.tuple("Bool", "true"));
            }
            String asked = given == null ? null : all.values.call(this, at, receiver, site, name, args, given.stream().map(g -> g.type).toList(), result);
            if (asked == null && receiver != null && (args.isEmpty() || given != null && given.stream().allMatch(ClassLowering::quiet))) {
                // Nobody misses the answer where nobody needs it.
                return op(result, at, "class.asked", List.of(receiver, literal(name, JavaFrontend.symbols.stringType, at)));
            }
            return asked != null ? asked : unsupported(at, "reflection (Class." + name + ")");
        }
        if (all.classes.containsKey(owner) && owner.isEnum() && sym.isStatic() && (sym.flags() & Flags.ENUM) == 0
                && (name.equals("values") && args.isEmpty() || name.equals("valueOf") && args.size() == 1)
                && isSynthetic(owner, sym)) {
            return name.equals("values") ? op(result, at, "enum.values", args)
                    : op(result, at, "enum.value_of", demanded("enum.value_of", args, given, 0));
        }
        if (direct && receiver != null && owner == JavaFrontend.symbols.objectType.tsym) {
            // What every object says of itself.
            if (name.equals("equals")) {
                return expr("\"Bool\"", at, Json.node("Binary", "op", Json.string("Eq"), "l", receiver, "r", args.getFirst()));
            }
            if (name.equals("hashCode")) {
                return op("\"I32\"", at, "identity", List.of(receiver));
            }
        }
        boolean made = owner.isRecord() && all.classes.containsKey(owner) && isSynthetic(owner, sym)
                && (name.equals("toString") || name.equals("hashCode") || name.equals("equals"));
        made |= site != null && TreeInfo.skipParens(site) instanceof JCIdent id && walkers.contains(id.sym);
        if (!made && (all.ours(owner) && !Lowering.isException(owner.type) || all.classes.containsKey(owner))) {
            if (owner.isRecord() && !sym.isStatic() && args.isEmpty() && isSynthetic(owner, sym)
                    && owner.getRecordComponents().stream().anyMatch(c -> c.name == sym.name)) {
                return expr(type(result), at, Json.node("Field", "obj", receiver, "class", Json.string(all.name(owner)),
                        "name", Json.string(name)));
            }
            Type on = sym.isStatic() ? null : JavaFrontend.types.asSuper(siteType, owner);
            if (on == null && !sym.isStatic()) {
                on = owner.type;
            }
            Type wide = wider(sym);
            String call = expr(type(wide != null ? wide : result), at, Json.node("Call", "class", Json.string(all.name(owner)), "on",
                    on == null ? "null" : type(on), "method", Json.string(all.methodName(sym)), "recv",
                    receiver == null ? "null" : receiver, "args", Json.list(args), "direct", direct ? "true" : "false",
                    "targs", Json.list(typeArguments(sym, instance))));
            return wide != null ? cast(call, type(result), at) : call;
        }
        if (receiver != null && siteType != null && JavaOps.functional(siteType) != null
                && (sym.flags() & (Flags.ABSTRACT | Flags.DEFAULT)) == Flags.ABSTRACT) {
            List<String> with = new ArrayList<>(List.of(receiver));
            with.addAll(args);
            return op(result, at, "call", with);
        }
        int chars = indexOf(sym.type.getParameterTypes(), ClassLowering::isChars);
        if (chars >= 0 && (name.equals("valueOf") || name.equals("copyValueOf") || name.equals("append") || name.equals("insert"))) {
            // An array of characters is a text here: all of it, or as many as the last two arguments say.
            boolean part = args.size() > chars + 1;
            String text = op("\"Str\"", at, part ? "str.from_range" : "text", args.subList(chars, args.size()));
            if (receiver == null) {
                return text;
            }
            return op(result, at, name.equals("append") ? "sb.push" : "sb.insert",
                    chars == 0 ? List.of(receiver, text) : List.of(receiver, args.get(0), text));
        }
        if (owner.type.tsym == JavaFrontend.types.boxedClass(JavaFrontend.symbols.charType) && (given == null || given.stream().allMatch(this::looks))) {
            // A character is a whole one here, never a half of a pair.
            switch (name) {
                case "isSurrogate", "isHighSurrogate", "isLowSurrogate", "isSurrogatePair" -> {
                    return expr(type(result), at, Json.tuple("Bool", "false"));
                }
                case "charCount" -> {
                    return literal(1, result, at);
                }
                default -> {
                }
            }
        }
        List<String> together = new ArrayList<>(args);
        if (receiver != null) {
            together.addFirst(receiver);
        }
        String special = given == null ? null : new LibraryCalls(this, at).lowered(owner, name, site, together, given, result);
        if (special != null) {
            return special;
        }
        // A class of the program that inherits the method from a library class or `Object`.
        String operation = JavaOps.operation(sym);
        if (operation == null && !sym.isStatic() && siteType != null) {
            // A method declared in a supertype that the table lists under the receiver's class.
            for (Type t : JavaFrontend.types.closure(JavaFrontend.types.erasure(siteType))) {
                for (Symbol s : t.tsym.members().getSymbolsByName(sym.name)) {
                    if (operation == null && s instanceof MethodSymbol o && o.params().size() == sym.params().size()) {
                        operation = JavaOps.operation(o);
                    }
                }
            }
        }
        if (operation == null) {
            return unsupported(at, owner.getQualifiedName() + "." + name + "/" + sym.type.getParameterTypes().size());
        }
        if (operation.equals("array.equals") && owner.getQualifiedName().contentEquals("java.util.Objects")
                && !given.stream().allMatch(e -> e.type.hasTag(TypeTag.ARRAY))) {
            return unsupported(at, "Objects.deepEquals of what need not be arrays");
        }
        if (operation.equals("stream.collect")) {
            for (var open : collectors.entrySet()) {
                if (args.getFirst().contains(open.getKey())) {
                    return unsupported(at, open.getValue());
                }
            }
        }
        if (operation.startsWith("big.") && self.getQualifiedName().toString().startsWith(Library.PREFIX)) {
            // The classes of the library here look at what they divide by.
            operation = operation.equals("big.div") ? "big.quotient" : operation.equals("big.rem") ? "big.rest" : operation;
        }
        if (operation.equals("for_each") && siteType != null && type(siteType).equals(DOCUMENT)) {
            receiver = op(Json.tuple("List", DOCUMENT), at, "json.array", List.of(receiver));
        }
        List<String> with = new ArrayList<>();
        if (receiver != null) {
            with.add(operation.equals("for_each") || operation.equals("iter") ? snapshot(receiver, siteType, at) : receiver);
        }
        if (operation.equals("into.collection") && result.getTypeArguments().size() == 3
                && (listed(result.getTypeArguments().last()) != null || all.collected(result.getTypeArguments().last()) != null)) {
            return gathered(result, args.getFirst(), at);
        }
        with.addAll(demanded(operation, args, given, with.size()));
        if ((operation.equals("list.of") || operation.equals("set.of")) && sym.isVarArgs() && given.size() == 1
                && given.getFirst().type.hasTag(TypeTag.ARRAY) && !JavaFrontend.types.elemtype(given.getFirst().type).isPrimitive()) {
            // The elements are those of an array that there is already.
            Type part = JavaFrontend.types.elemtype(given.getFirst().type);
            with.set(0, op(Json.tuple("List", type(part)), at, "array.to_list", List.of(with.getFirst())));
            operation = operation.equals("list.of") ? "list.frozen_copy" : "set.frozen_copy";
        }
        if (operation.equals("stream.of_items") && sym.isVarArgs() && given.size() == 1 && given.getFirst().type.hasTag(TypeTag.ARRAY)
                && !JavaFrontend.types.elemtype(given.getFirst().type).isPrimitive()) {
            operation = "array.stream";
        }
        if ((operation.equals("list.of") || operation.equals("set.of")) && !sym.isVarArgs() && given.size() == 1
                && given.getFirst().type.hasTag(TypeTag.ARRAY)) {
            // One element, which is an array: the items of an array alone would be the elements.
            with.set(0, op(given.getFirst().type, at, "same_value", List.of(with.getFirst())));
        }
        Type character = JavaFrontend.symbols.charType;
        Type code = JavaFrontend.symbols.intType;
        if (name.equals("appendCodePoint") || name.equals("toChars") || name.equals("toString") && owner.type.tsym
                == JavaFrontend.types.boxedClass(character) && sym.isStatic()) {
            // The number of a character stands for the character.
            Type from = sym.type.getParameterTypes().head;
            with.add(from.hasTag(TypeTag.INT) ? op(character, at, "char.of_code", List.of(with.removeLast()))
                    : convert(with.removeLast(), from, character, at));
            return name.equals("toChars") ? expr(type(result), at, Json.tuple("Items", Json.list(with))) : op(result, at, operation, with);
        }
        if (operation.startsWith("char.") && sym.type.getParameterTypes().head.hasTag(TypeTag.INT) && !operation.equals("char.from_digit")) {
            with.set(0, op(character, at, "char.of_code", List.of(with.getFirst())));
            return result.hasTag(TypeTag.INT) && sym.type.getParameterTypes().size() == 1 && !operation.equals("char.number")
                    ? convert(op(character, at, operation, with), character, code, at) : op(result, at, operation, with);
        }
        if (name.equals("codePointAt")) {
            boolean letters = sym.type.getParameterTypes().head.hasTag(TypeTag.ARRAY);
            return convert(letters ? expr("\"Char\"", at, Json.node("Index", "array", with.get(0), "index", with.get(1)))
                    : op(character, at, operation, with), character, code, at);
        }
        var numbers = sym.type.getParameterTypes();
        if (operation.startsWith("math.") && numbers.size() == 2 && numbers.head.hasTag(TypeTag.LONG) && numbers.last().hasTag(TypeTag.INT)) {
            // `Math.floorMod(long, int)` and its kin.
            with.set(1, convert(with.get(1), code, numbers.head, at));
            return result.hasTag(TypeTag.INT) ? convert(op(numbers.head, at, operation, with), numbers.head, code, at) : op(result, at, operation, with);
        }
        if (operation.endsWith("+1")) {
            operation = operation.substring(0, operation.length() - 2);
            var like = sym.type.getParameterTypes();
            with.add(literal(1, like.isEmpty() ? result : like.head, at));
        }
        return chain(result, at, operation, with);
    }

    /** Whether the statement goes somewhere else at its end. */
    private static boolean ends(JCStatement s) {
        return switch (s) {
            case JCBlock b -> !b.stats.isEmpty() && ends(b.stats.last());
            case JCReturn r -> true;
            case JCThrow t -> true;
            case JCBreak b -> true;
            case JCContinue c -> true;
            default -> false;
        };
    }

    /** What the condition always is, as no character here is half of a pair, or null. */
    private Boolean certain(JCExpression e) {
        return switch (TreeInfo.skipParens(e)) {
            case JCUnary u when u.hasTag(JCTree.Tag.NOT) -> certain(u.arg) instanceof Boolean b ? !b : null;
            case JCBinary b when b.hasTag(JCTree.Tag.AND) || b.hasTag(JCTree.Tag.OR) -> {
                boolean decides = b.hasTag(JCTree.Tag.OR);
                Boolean left = certain(b.lhs);
                Boolean right = certain(b.rhs);
                yield left != null && left == decides || right != null && right == decides && looks(b.lhs) ? Boolean.valueOf(decides)
                        : left != null && right != null ? Boolean.valueOf(!decides) : null;
            }
            case JCMethodInvocation m when TreeInfo.symbol(m.meth) instanceof MethodSymbol s && !all.classes.containsKey(s.owner)
                    && s.owner.type.tsym == JavaFrontend.types.boxedClass(JavaFrontend.symbols.charType)
                    && HALVES.contains(s.name.toString()) && m.args.stream().allMatch(this::looks) -> false;
            default -> null;
        };
    }

    private static final Set<String> HALVES = Set.of("isSurrogate", "isHighSurrogate", "isLowSurrogate", "isSurrogatePair");

    /** The methods that only look at things, and those that do more. */
    private final Map<MethodSymbol, Boolean> looking = new HashMap<>();

    /** Whether a call of the method, whichever of the program's own it is, only looks at things. */
    private boolean looks(MethodSymbol m) {
        Boolean known = looking.putIfAbsent(m, false);
        if (known != null) {
            return known;
        }
        boolean out = true;
        for (MethodSymbol o : all.reached.methods) {
            if (o == m || o.name == m.name && o.owner instanceof ClassSymbol c && o.overrides(m, c, JavaFrontend.types, false)) {
                out &= all.reached.declaration(o) instanceof JCMethodDecl d && d.body != null
                        && d.body.stats.size() == 1 && d.body.stats.head instanceof JCReturn r && r.expr != null && looks(r.expr);
            }
        }
        looking.put(m, out);
        return out;
    }

    /** Whether computing the value only looks at things. */
    private boolean looks(JCExpression e) {
        boolean[] acts = {false};
        new TreeScanner() {
            @Override
            public void visitAssign(JCAssign tree) {
                acts[0] = true;
            }

            @Override
            public void visitAssignop(JCAssignOp tree) {
                acts[0] = true;
            }

            @Override
            public void visitUnary(JCUnary tree) {
                acts[0] |= !(tree.getTag() == JCTree.Tag.NEG || tree.getTag() == JCTree.Tag.NOT || tree.getTag() == JCTree.Tag.COMPL);
                super.visitUnary(tree);
            }

            @Override
            public void visitNewClass(JCNewClass tree) {
                acts[0] = true;
            }

            @Override
            public void visitApply(JCMethodInvocation tree) {
                if (TreeInfo.symbol(tree.meth) instanceof MethodSymbol m && all.classes.containsKey(m.owner) && looks(m)) {
                    super.visitApply(tree);
                    return;
                }
                Symbol called = TreeInfo.symbol(tree.meth);
                acts[0] |= !Set.of("charAt", "codePointAt", "codePointBefore", "length", "get", "size").contains(TreeInfo.name(tree.meth).toString())
                        || all.classes.containsKey(called.owner);
                super.visitApply(tree);
            }
        }.scan(e);
        return !acts[0];
    }

    /** The classes of the program that objects of the class have fields of. */
    private static List<ClassSymbol> parts(ClassSymbol c, Lowering all) {
        List<ClassSymbol> out = new ArrayList<>();
        for (ClassSymbol s = c; all.classes.containsKey(s); s = (ClassSymbol) JavaFrontend.types.supertype(s.type).tsym) {
            out.addFirst(s);
        }
        return out;
    }

    /** Whether {@code Object.clone} copies the objects of the class. */
    private static boolean copied(ClassSymbol c) {
        return JavaFrontend.types.isSubtype(c.type, JavaFrontend.symbols.cloneableType);
    }

    /** A copy of the field, which is of the class {@code part}, from the object that the local {@code of} has. */
    private String copy(ClassSymbol part, String field, String of, JCTree at) {
        String name = Json.string(field);
        String owner = Json.string(all.name(part));
        String from = expr(of, at, Json.node("Field", "obj", expr(type(self.type), at, Json.tuple("Local", Json.string("of"))), "class", owner, "name", name));
        String to = expr(of, at, Json.node("Field", "obj", expr(type(self.type), at, "\"This\""), "class", owner, "name", name));
        return stmt(at, Json.tuple("Expr", expr(of, at, Json.node("Assign", "target", to, "value", from))));
    }

    /** What {@code Object.clone} does for the class: a new object with what is in the fields of this one. */
    private void copies(List<String> methods) {
        if (self.isInterface() || self.isEnum() || self.isRecord() || !copied(self)) {
            return;
        }
        List<String> made = null;
        if (all.reached.created.contains(self)) {
            String type = type(self.type);
            List<String> body = new ArrayList<>();
            for (ClassSymbol part : parts(self, all)) {
                ownFields(part).forEach(h -> body.add(copy(part, h, hiddenType(part, h), tree)));
                for (JCTree def : all.classes.get(part).defs) {
                    if (def instanceof JCVariableDecl v && !v.sym.isStatic() && all.reached.uses(v.sym)) {
                        body.add(copy(part, v.name.toString(), type(JavaFrontend.types.memberType(self.type, v.sym)), v));
                    }
                }
            }
            methods.add(method("<copied>", "copied", "Ctor", List.of(param("of", type)), type, body, List.of(), line(tree)));
            made = List.of(stmt(tree, Json.tuple("Return", expr(type, tree, Json.node("New", "ctor", "\"<copied>\"", "args",
                    Json.list(List.of(expr(type, tree, "\"This\""))))))));
        }
        methods.add(method("<copy>", "copy", "Instance", List.of(), type(self.type), made, List.of(), line(tree)));
    }

    /** What {@code method} says of the type that the literal {@code Type.class} names; null for anything else. */
    private static String nameOf(JCTree literal, String method) {
        if (!(literal instanceof JCFieldAccess s) || !s.name.contentEquals("class") || s.selected.type.hasTag(TypeTag.ARRAY)) {
            return null;
        }
        TypeSymbol of = s.selected.type.tsym;
        return switch (method) {
            case "getSimpleName" -> of.getSimpleName().toString();
            case "getName", "getTypeName" -> of.flatName().toString();
            case "getCanonicalName" -> of.getQualifiedName().toString();
            default -> null;
        };
    }

    private static boolean backwards(String name) {
        return name.equals("descendingKeySet") || name.equals("descendingSet");
    }

    /** {@code Map.entry(key, value)}. */
    static boolean isEntry(JCExpression e) {
        return TreeInfo.skipParens(e) instanceof JCMethodInvocation m && TreeInfo.symbol(m.meth) instanceof MethodSymbol s
                && s.name.contentEquals("entry") && s.owner.getQualifiedName().contentEquals("java.util.Map");
    }

    /**
     * Whether equal objects of the type are the same object: none that the program makes has an
     * {@code equals} of its own.
     */
    boolean comparesIdentity(Type t) {
        return all.classes.containsKey(t.tsym) && all.reached.created.stream()
                .filter(c -> c.isSubClass(t.tsym, JavaFrontend.types))
                .allMatch(c -> c.isEnum() || !c.isRecord() && JavaFrontend.types.closure(c.type).stream()
                        .flatMap(s -> StreamSupport.stream(s.tsym.members().getSymbolsByName(JavaFrontend.table.equals).spliterator(), false))
                        .noneMatch(m -> m instanceof MethodSymbol e && all.classes.containsKey(e.owner) && e.params().size() == 1));
    }

    /** Whether the method is one that javac makes up: a record's accessor, an enum's {@code values}. */
    boolean isSynthetic(ClassSymbol owner, MethodSymbol m) {
        for (JCTree def : all.classes.get(owner).defs) {
            if (def instanceof JCMethodDecl d && d.sym == m) {
                return (d.mods.flags & (Flags.GENERATEDCONSTR | Flags.GENERATED_MEMBER)) != 0;
            }
        }
        return true;
    }

    /** The arguments that a class's constructor takes besides its own: the outer instance and the captured locals. */
    List<String> hidden(ClassSymbol c, JCExpression encl, JCTree at) {
        List<String> out = new ArrayList<>();
        if (all.classes.containsKey(c)) {
            if (all.usesOuter(c)) {
                out.add(encl != null ? needed(value(encl), encl) : receiver((ClassSymbol) Lowering.enclosingClass(c), at));
            }
            for (VarSymbol v : all.captures(c)) {
                out.add(local(v, at));
            }
        }
        return out;
    }

    String create(JCNewClass n) {
        ClassSymbol c = (ClassSymbol) n.type.tsym;
        JavaFrontend.raised |= c.getQualifiedName().contentEquals(JavaFrontend.CHANGED);
        if (n.def != null) {
            c = n.def.sym;
            Type base = c.getInterfaces().isEmpty() ? c.getSuperclass() : c.getInterfaces().head;
            JCMethodDecl only = onlyFunction(n);
            if (only != null) {
                return anonymousFunction(n, base, only);
            }
            if (!all.ours(base.tsym) && JavaOps.functional(base) == null && !base.tsym.getQualifiedName().contentEquals("java.lang.Object")) {
                return unsupported(n, base, "an anonymous subclass of " + base.tsym.getQualifiedName());
            }
        }
        Type varargs = n.varargsElement;
        MethodSymbol ctor = (MethodSymbol) n.constructor;
        if (all.classes.containsKey(c)) {
            List<String> args = hidden(c, n.def == null ? n.encl : null, n);
            // The constructor of `shop.new Rule() { ... }` takes the shop before what is given.
            boolean qualified = n.def != null && n.encl != null && c.getInterfaces().isEmpty();
            List<String> given = arguments(qualified ? n.args.prepend(n.encl) : n.args, n.constructor, n.constructorType, varargs, n);
            if (qualified) {
                given.set(0, needed(given.getFirst(), n.encl));
            }
            args.addAll(given);
            Type type = n.def != null ? c.type : n.type;
            if (c != self && all.statics.late(c)) {
                if (n.args.stream().anyMatch(a -> all.statics.seen((ClassSymbol) type.tsym, a) != null)) {
                    return unsupported(n, "arguments of new " + c.name + " that can be seen to run before its static code");
                }
                return added(c, "<make>" + all.methodName(ctor), type(type), args, n);
            }
            return expr(type(type), n, Json.node("New", "ctor", Json.string(all.methodName(ctor)), "args", Json.list(args)));
        }
        if (Lowering.isException(n.type)) {
            List<String> args = new ArrayList<>();
            n.args.forEach(a -> args.add(value(a)));
            if (n.type.tsym.getQualifiedName().contentEquals("java.lang.AssertionError") && args.size() == 1
                    && (isString(n.args.head.type) || TreeInfo.skipParens(n.args.head) instanceof JCTypeCast t && t.expr.type.hasTag(TypeTag.BOT))) {
                // `String.valueOf` of what it is given.
                args.set(0, op(JavaFrontend.symbols.stringType, n, "text", List.of(value(n.args.head))));
            }
            if (n.type.tsym.getQualifiedName().contentEquals("java.io.UncheckedIOException")) {
                JCExpression cause = n.args.last();
                args.set(args.size() - 1, needed(args.getLast(), cause));
            }
            return expr(type(n.type), n, Json.node("New", "ctor", "\"library\"", "args", Json.list(args)));
        }
        String name = c.getQualifiedName().toString();
        if (name.equals("java.util.Scanner") && n.args.head.toString().equals("System.in")) {
            return op(n.type, n, "input.new", List.of());
        }
        if (name.equals("java.io.BufferedReader") && n.args.head instanceof JCNewClass r && r.args.head.toString().equals("System.in")
                && r.clazz.type.tsym.getQualifiedName().contentEquals("java.io.InputStreamReader") && r.args.size() == 1) {
            return op(n.type, n, "input.new", List.of());
        }
        List<String> args = arguments(n.args, n.constructor, n.constructorType, varargs, n);
        Type first = n.args.isEmpty() ? null : n.args.head.type;
        boolean sized = first != null && first.isPrimitive();
        boolean compared = first != null && JavaOps.functional(first) != null;
        if (JavaOps.isTool(n.type)) {
            return expr("\"Any\"", n, "\"Null\"");
        }
        String operation = switch (name) {
            case "java.io.File" -> args.size() == 1 || isString(first) ? "path.of" : "path.join";
            case "java.math.BigInteger" -> args.size() == 1 && isString(first) ? "big.parse" : null;
            case "java.util.UUID" -> "uuid.of";
            case "java.io.InputStreamReader", "java.io.StringReader" -> "same_value";
            case "java.io.FileReader", "java.io.FileInputStream" -> "fs.read_text";
            case "java.io.BufferedReader" -> !JavaFrontend.reads ? "lines.of"
                    : TreeInfo.skipParens(n.args.head) instanceof JCIdent ? "input.new" : null;
            case "java.util.ArrayList", "java.util.Stack", "java.util.Vector", "java.util.concurrent.CopyOnWriteArrayList" ->
                    first == null ? "list.new" : sized ? "list.sized" : "list.copy";
            case "java.util.LinkedList", "java.util.ArrayDeque", "java.util.concurrent.ConcurrentLinkedQueue",
                    "java.util.concurrent.ConcurrentLinkedDeque" ->
                    first == null || sized ? "deque.new" : "deque.copy";
            case "java.util.PriorityQueue" -> first == null || sized && args.size() == 1 ? "heap.new"
                    : compared || sized ? "heap.new_by" : "heap.copy";
            // An entry that a map drops with its key is one that nobody can ask for any more.
            case "java.util.HashMap", "java.util.WeakHashMap" -> first == null || sized ? "map.new_hash" : "map.copy_hash";
            case "java.util.concurrent.ConcurrentHashMap", "java.util.Hashtable" -> first == null || sized ? "map.new_concurrent" : "map.copy_concurrent";
            case "java.util.IdentityHashMap" -> {
                Type key = n.type.getTypeArguments().isEmpty() ? null : n.type.getTypeArguments().head;
                boolean fresh = first == null || sized;
                yield key == null ? null : comparesIdentity(key) ? fresh ? "map.new_hash" : "map.copy_hash"
                        : fresh && all.classes.containsKey(key.tsym) ? "map.new_identity" : null;
            }
            case "java.util.LinkedHashMap" -> first == null || sized && args.size() < 3 ? "map.new_linked"
                    : sized ? null : "map.copy_linked";
            case "java.util.TreeMap", "java.util.concurrent.ConcurrentSkipListMap" -> first == null ? "map.new_tree" : compared ? "map.new_tree_by" : "map.copy_tree";
            case "java.util.EnumMap" -> "map.new_tree";
            case "java.util.HashSet" -> first == null || sized ? "set.new_hash" : "set.copy_hash";
            case "java.util.LinkedHashSet", "java.util.concurrent.CopyOnWriteArraySet" -> first == null || sized ? "set.new_linked" : "set.copy_linked";
            case "java.util.TreeSet", "java.util.concurrent.ConcurrentSkipListSet" -> first == null ? "set.new_tree" : compared ? "set.new_tree_by" : "set.copy_tree";
            case "java.lang.StringBuilder", "java.lang.StringBuffer" -> first == null || sized ? "sb.new" : "sb.from";
            case "java.lang.String" -> first == null ? null : first.hasTag(TypeTag.ARRAY)
                    ? ((ArrayType) first).elemtype.hasTag(TypeTag.BYTE) ? args.size() < 3 || LibraryCalls.steady(n.args.get(1)) ? "str.from_bytes" : null
                            : (args.size() == 3 ? "str.from_range" : "text") : "str.same";
            case "java.util.Random" -> first == null ? "rand.new" : "rand.seeded";
            case "java.util.AbstractMap.SimpleEntry", "java.util.AbstractMap.SimpleImmutableEntry" ->
                    args.size() == 2 ? "entry.new" : null;
            case "java.lang.Thread" -> first != null && !sized && !isString(first) && args.size() < 3 ? "thread.with" : null;
            case "java.util.concurrent.ForkJoinPool" -> "pool.new";
            case "java.util.concurrent.atomic.AtomicInteger", "java.util.concurrent.atomic.AtomicLong",
                    "java.util.concurrent.atomic.AtomicBoolean" -> "atomic.of";
            case "java.lang.Object" -> null;
            default -> null;
        };
        if (operation == null) {
            return unsupported(n, "new " + name + "/" + n.args.size()
                    + (name.equals("java.util.IdentityHashMap") ? " with keys that have an equals of their own" : ""));
        }
        if (operation.equals("str.from_bytes") && args.size() > 2) {
            // The part from the second argument on, as many bytes as the third says.
            String end = expr("\"I32\"", n, Json.node("Binary", "op", "\"Add\"", "l", args.get(1), "r", args.get(2)));
            args.set(0, op(first, n, "array.copy_range", List.of(args.get(0), args.get(1), end)));
            args.subList(1, 3).clear();
        }
        if (operation.equals("atomic.of") && args.isEmpty()) {
            args.add(name.endsWith("Boolean") ? expr("\"Bool\"", n, Json.tuple("Bool", "false"))
                    : literal(0, name.endsWith("Long") ? JavaFrontend.symbols.longType : JavaFrontend.symbols.intType, n));
        }
        if (operation.equals("thread.with") && args.size() == 2 && !JavaFrontend.names && LibraryCalls.steady(n.args.get(1))) {
            // Nothing asks for its name.
            args = args.subList(0, 1);
        }
        if (operation.equals("str.from_bytes") && args.size() == 2 && utf8(n.args.get(1))
                || operation.equals("same_value") || operation.equals("lines.of")) {
            args = args.subList(0, 1);
        }
        if (sized && operation.endsWith(".new_hash")) {
            // The size of the table shows in the order of its keys.
            if (args.size() > 1 && !n.args.get(1).toString().matches("0?\\.75[fFdD]?")) {
                return unsupported(n, "a load factor other than 0.75");
            }
            args = args.subList(0, 1);
        } else if (operation.endsWith(".new") && !operation.equals("entry.new") || operation.contains(".new_") && sized
                || operation.endsWith("new_tree") || operation.equals("list.sized")) {
            args = operation.equals("heap.new_by") ? args.subList(args.size() - 1, args.size()) : List.of();
            operation = operation.equals("list.sized") ? "list.new" : operation;
        }
        return op(n.type, n, operation, args);
    }

    /** The one method of an anonymous class of a library's function type, where that is all it has and uses. */
    JCMethodDecl onlyFunction(JCNewClass n) {
        if (n.def == null) {
            return null;
        }
        ClassSymbol c = n.def.sym;
        Type base = c.getInterfaces().isEmpty() ? c.getSuperclass() : c.getInterfaces().head;
        List<JCTree> own = n.def.defs.stream().filter(d -> !(d instanceof JCMethodDecl m && m.sym.isConstructor())).toList();
        if (JavaOps.functional(base) == null || all.library.contains(base.tsym) || own.size() != 1
                || !(own.get(0) instanceof JCMethodDecl only)) {
            return null;
        }
        boolean[] usesOwn = new boolean[1];
        new com.sun.tools.javac.tree.TreeScanner() {
            @Override
            public void visitIdent(JCIdent id) {
                usesOwn[0] |= id.sym != null && !id.sym.isStatic() && (id.sym.kind == Kind.MTH || id.sym.kind == Kind.VAR)
                        && id.sym.owner instanceof ClassSymbol of && c.isSubClass(of, JavaFrontend.types);
            }
        }.scan(only.body);
        return usesOwn[0] ? null : only;
    }

    /** An anonymous class of a library's function type is a lambda, where its one method is all it has. */
    String anonymousFunction(JCNewClass n, Type base, JCMethodDecl only) {
        List<String> params = new ArrayList<>();
        for (JCVariableDecl p : only.params) {
            params.add(Json.object("name", Json.string(declare(p.sym)), "ty", type(p.type)));
        }
        return expr(type(base), n, Json.node("Lambda", "params", Json.list(params), "body", Json.list(nested(only.body.stats))));
    }

    String array(JCNewArray n) {
        if (n.elems != null) {
            Type element = ((ArrayType) n.type).elemtype;
            List<String> items = n.elems.stream().map(e -> value(e, element)).toList();
            return expr(type(n.type), n, Json.tuple("Items", Json.list(items)));
        }
        List<String> dims = n.dims.stream().map(d -> value(d, JavaFrontend.symbols.intType)).toList();
        return expr(type(n.type), n, Json.tuple("NewArray", Json.list(dims)));
    }

    /** The statements of a lambda's or a nested method's body, whose jumps do not leave it. */
    List<String> nested(List<? extends JCStatement> body) {
        List<JCTree> outerTargets = new ArrayList<>(targets);
        List<String> outerBefore = before;
        targets.clear();
        List<String> out = statements(body);
        targets.addAll(outerTargets);
        before = outerBefore;
        return out;
    }

    String lambda(JCLambda l) {
        List<String> params = new ArrayList<>();
        for (JCVariableDecl p : l.params) {
            params.add(Json.object("name", Json.string(declare(p.sym)), "ty", type(p.sym.type)));
        }
        Type result = descriptor(l.type).getReturnType();
        List<String> body;
        if (l.body instanceof JCExpression e) {
            List<String> outerBefore = before;
            before = new ArrayList<>();
            boolean isVoid = result.hasTag(TypeTag.VOID);
            String v = isVoid ? value(e) : value(e, result);
            body = new ArrayList<>(before);
            body.add(stmt(e, isVoid ? Json.tuple("Expr", v) : Json.tuple("Return", v)));
            before = outerBefore;
        } else {
            Type outerResult = this.result;
            this.result = result;
            body = nested(((JCBlock) l.body).stats);
            this.result = outerResult;
        }
        return function(l, l.type, params, body);
    }

    /** A function value; one of the program's own interfaces becomes a class with what it captures. */
    String function(JCTree at, Type type, List<String> params, List<String> body) {
        if (!all.ours(type.tsym)) {
            return expr(type(type), at, Json.node("Lambda", "params", Json.list(params), "body", Json.list(body)));
        }
        if (at == given) {
            return expr(Json.tuple("Fn", "[]", "\"Void\""), at, Json.node("Lambda", "params", Json.list(params), "body", Json.list(body)));
        }
        MethodSymbol m = (MethodSymbol) JavaFrontend.types.findDescriptorSymbol(type.tsym);
        return expr(type(type), at, Json.node("Lambda", "params", Json.list(params), "body", Json.list(body), "method",
                Json.string(all.methodName(m))));
    }

    String reference(JCMemberReference r) {
        Type descriptor = descriptor(r.type);
        List<String> params = new ArrayList<>();
        List<String> args = new ArrayList<>();
        List<Type> given = descriptor.getParameterTypes();
        parameters(given, params, args, r);
        Type result = descriptor.getReturnType();
        MethodSymbol sym = (MethodSymbol) r.sym;
        String body;
        Type produced;
        if (sym.isConstructor()) {
            if (r.expr.type.hasTag(TypeTag.ARRAY)) {
                body = expr(type(r.expr.type), r, Json.tuple("NewArray", Json.list(args)));
                produced = r.expr.type;
            } else {
                ClassSymbol c = (ClassSymbol) sym.owner;
                produced = r.expr.type;
                if (c != self && all.statics.late(c)) {
                    body = unsupported(r, "a reference to a constructor of " + c.name + ", whose static code can be seen");
                } else if (all.classes.containsKey(c)) {
                    List<String> with = hidden(c, null, r);
                    with.addAll(converted(args, given, sym.type.getParameterTypes(), r));
                    Type made = c.type.getTypeArguments().isEmpty() ? c.type : r.expr.type.isParameterized() ? r.expr.type : result;
                    body = expr(type(made), r, Json.node("New", "ctor", Json.string(all.methodName(sym)), "args", Json.list(with)));
                } else if (Lowering.isException(c.type)) {
                    body = expr(type(c.type), r, Json.node("New", "ctor", "\"library\"", "args", Json.list(args)));
                } else {
                    String operation = switch (c.getQualifiedName().toString()) {
                        case "java.util.ArrayList" -> "list.new";
                        case "java.util.HashMap", "java.util.WeakHashMap" -> "map.new_hash";
                        case "java.util.LinkedHashMap" -> "map.new_linked";
                        case "java.util.TreeMap" -> "map.new_tree";
                        case "java.util.HashSet" -> "set.new_hash";
                        case "java.util.LinkedHashSet" -> "set.new_linked";
                        case "java.util.TreeSet" -> "set.new_tree";
                        case "java.util.LinkedList", "java.util.ArrayDeque" -> "deque.new";
                        case "java.lang.StringBuilder" -> args.isEmpty() ? "sb.new" : "sb.from";
                        default -> null;
                    };
                    if (operation != null && !args.isEmpty() && operation.contains("new")) {
                        // How much room there is to be, or what is in it from the start.
                        Type first = sym.type.getParameterTypes().head;
                        if (first.isPrimitive()) {
                            args = List.of();
                        } else if (Set.of("java.util.Collection", "java.util.Map").contains(first.tsym.getQualifiedName().toString())) {
                            operation = operation.replace("new", "copy");
                        } else {
                            operation = null;
                        }
                    }
                    if (operation == null) {
                        return unsupported(r, "the reference " + r);
                    }
                    body = op(result, r, operation, args);
                }
            }
        } else if (printer(r.expr)) {
            body = op("\"Void\"", r, ((JCFieldAccess) r.expr).name + "." + sym.name, args);
            produced = result;
        } else {
            String receiver = null;
            Type site = r.expr.type;
            List<Type> formals = sym.type.getParameterTypes();
            List<Type> rest = given;
            if (!sym.isStatic()) {
                if (r.kind == JCMemberReference.ReferenceKind.UNBOUND) {
                    receiver = args.remove(0);
                    receiver = given.get(0).isPrimitive() ? convert(receiver, given.get(0), site, r)
                            : needed(receiver, given.get(0), r);
                    rest = given.subList(1, given.size());
                    if (!site.isParameterized() && !site.tsym.type.getTypeArguments().isEmpty()) {
                        site = given.get(0);
                    }
                } else {
                    receiver = r.kind == JCMemberReference.ReferenceKind.SUPER ? self(r)
                            : once(needed(value(r.expr), r.expr), r.expr, r.expr.type);
                }
                formals = JavaFrontend.types.memberType(site, sym).getParameterTypes();
            }
            if (sym.isVarArgs() && r.varargsElement != null) {
                // Those that the method takes any number of become an array.
                int fixed = formals.size() - 1;
                List<String> more = new ArrayList<>();
                for (int i = fixed; i < args.size(); i++) {
                    more.add(convert(args.get(i), rest.get(i), r.varargsElement, r));
                }
                args.subList(fixed, args.size()).clear();
                args.add(expr(Json.tuple("Array", type(r.varargsElement)), r, Json.tuple("Items", Json.list(more))));
                rest = new ArrayList<>(rest.subList(0, fixed));
                rest.add(formals.getLast());
            }
            List<String> with = sym.type.getTypeArguments().isEmpty() ? converted(args, rest, formals, r) : args;
            // What the call gives: the method's own result, or where that is generic the wanted one.
            Type declared = sym.isStatic() ? sym.type.getReturnType() : JavaFrontend.types.memberType(site, sym).getReturnType();
            Type instance = r.referentType != null && !r.referentType.getParameterTypes().isEmpty() ? r.referentType
                    : new MethodType(com.sun.tools.javac.util.List.from(rest), result, com.sun.tools.javac.util.List.nil(), sym.owner.type.tsym);
            produced = declared.hasTag(TypeTag.VOID) || sym.type.getTypeArguments().isEmpty() ? declared
                    : r.referentType != null ? r.referentType.getReturnType() : result;
            String asked = ClassValues.is(site) && !sym.isStatic() && r.kind != JCMemberReference.ReferenceKind.UNBOUND
                    ? all.values.call(this, r, receiver, r.expr, sym.name.toString(), with, rest, produced) : null;
            body = asked != null ? asked : invoke(r, sym, instance, receiver, sym.isStatic() ? null : site, null, with, null, produced,
                    r.kind == JCMemberReference.ReferenceKind.SUPER);
        }
        String statement = result.hasTag(TypeTag.VOID) ? Json.tuple("Expr", body)
                : Json.tuple("Return", convert(body, produced, result, r));
        return function(r, r.type, params, List.of(stmt(r, statement)));
    }

    List<String> converted(List<String> args, List<Type> from, List<Type> to, JCTree at) {
        List<String> out = new ArrayList<>();
        for (int i = 0; i < args.size(); i++) {
            out.add(i < to.size() && !to.get(i).hasTag(TypeTag.TYPEVAR) ? convert(args.get(i), from.get(i), to.get(i), at) : args.get(i));
        }
        return out;
    }

    // ---- statements

    Type result;

    String stmt(JCTree at, String kind) {
        return "{\"l\":" + line(at) + ",\"k\":" + kind + "}";
    }

    List<String> statements(List<? extends JCStatement> body) {
        List<String> out = new ArrayList<>();
        for (int at = 0; at < body.size(); at++) {
            JCStatement s = body.get(at);
            int end = Library.threads && !Library.asksLocks ? held(body, at) : 0;
            if (end > 0) {
                // What a lock keeps together is a block of its own, as with `synchronized`.
                List<String> inside = new ArrayList<>(List.of(mark(s)));
                inside.addAll(statements(body.subList(at + 1, end - 1)));
                if (body.get(end - 1) instanceof JCTry t) {
                    com.sun.tools.javac.util.List<JCStatement> last = t.finalizer.stats;
                    t.finalizer.stats = com.sun.tools.javac.util.List.from(last.subList(0, last.size() - 1));
                    boolean plain = t.finalizer.stats.isEmpty() && t.catchers.isEmpty() && t.resources.isEmpty();
                    inside.addAll(statements(plain ? t.body.stats : List.of(t)));
                    t.finalizer.stats = last;
                }
                out.add(stmt(s, Json.tuple("Block", Json.list(inside))));
                at = end - 1;
                continue;
            }
            if (s instanceof JCIf i && i.elsepart == null && Boolean.TRUE.equals(certain(i.cond)) && ends(i.thenpart)) {
                // Nothing comes to what follows.
                out.addAll(statements(i.thenpart instanceof JCBlock b ? b.stats : List.of(i.thenpart)));
                return out;
            }
            if (absent(s) instanceof JCMethodInvocation asks) {
                String name = value(asks.args.head);
                Type missing = JavaFrontend.elements.getTypeElement("java.lang.ClassNotFoundException").type;
                out.add(stmt(s, Json.tuple("Throw", expr(type(missing), asks, Json.node("New", "ctor", "\"library\"", "args", Json.list(List.of(name)))))));
                return out;
            }
            List<String> outer = before;
            before = new ArrayList<>();
            here = s;
            String text = JavaFrontend.strict ? statement(s) : statementOrMarker(s);
            out.addAll(before);
            before = outer;
            if (text != null) {
                out.add(text);
            }
        }
        return out;
    }

    /** What says that a block is one for all threads that lock the same object. */
    private String mark(JCTree at) {
        return stmt(at, Json.tuple("Expr", op("\"Void\"", at, "lock.known", List.of())));
    }

    /**
     * Where the statements end that begin with {@code lock.lock();} at {@code from} and end with {@code
     * lock.unlock();} or with a {@code try} whose {@code finally} does that; 0 if they are no such ones.
     */
    private static int held(List<? extends JCStatement> body, int from) {
        JCExpression lock = onLock(body.get(from), "lock");
        if (lock == null) {
            return 0;
        }
        String name = lock.toString();
        for (int i = from + 1; i < body.size(); i++) {
            JCStatement s = body.get(i);
            JCStatement last = s instanceof JCTry t && t.finalizer != null ? t.finalizer.stats.last() : s;
            JCExpression open = last == null ? null : onLock(last, "unlock");
            if (open != null && open.toString().equals(name)) {
                return i + 1;
            }
            if (s instanceof JCVariableDecl) {
                return 0;
            }
        }
        return 0;
    }

    /** What the statement calls the method of a lock on. */
    private static JCExpression onLock(JCStatement s, String method) {
        return s instanceof JCExpressionStatement x && x.expr instanceof JCMethodInvocation c
                && c.meth instanceof JCFieldAccess a && a.name.contentEquals(method) && c.args.isEmpty()
                && a.selected.type != null && a.selected.type.tsym.name.toString().endsWith("Lock") ? a.selected : null;
    }

    /** The statement, or a marker for all of it where only a part of it has no counterpart. */
    private String statementOrMarker(JCStatement s) {
        int loops = targets.size();
        int values = yields.size();
        try {
            return statement(s);
        } catch (RuntimeException e) {
            targets.subList(loops, targets.size()).clear();
            yields.subList(values, yields.size()).clear();
            before = new ArrayList<>();
            String what = e instanceof Open o ? o.what : "the front end fails here: " + e;
            if (s instanceof JCVariableDecl v) {
                return stmt(v, Json.node("Let", "name", Json.string(declare(v.sym)), "ty", type(v.type), "init", unsupported(v, v.type, what)));
            }
            return stmt(s, Json.tuple("Expr", unsupported(s, what)));
        }
    }

    /** {@code Class.forName("some.other.Library")}, which the statement begins with, of a class that is not there. */
    private static JCMethodInvocation absent(JCStatement s) {
        JCExpression first = s instanceof JCVariableDecl v ? v.init : s instanceof JCExpressionStatement e ? e.expr : null;
        if (first instanceof JCAssign a) {
            first = a.rhs;
        }
        return first instanceof JCMethodInvocation m && TreeInfo.symbol(m.meth) instanceof MethodSymbol asked
                && asked.name.contentEquals("forName") && asked.owner.getQualifiedName().contentEquals("java.lang.Class")
                && m.args.head.type.constValue() instanceof String name && !name.startsWith("[")
                && JavaFrontend.elements.getTypeElement(name.replace('$', '.')) == null ? m : null;
    }

    List<String> body(JCStatement s) {
        return statements(s instanceof JCBlock b ? b.stats : s == null ? List.of() : List.of(s));
    }

    String loop(JCTree at, JCTree target, String cond, List<String> update, List<String> body, boolean after) {
        return stmt(at, Json.node("Loop", "label", label(target), "cond", cond == null ? "null" : cond, "update",
                Json.list(update), "body", Json.list(body), "after", after ? "true" : "false"));
    }

    String label(JCTree target) {
        return labels.containsKey(target) ? Json.string(labels.get(target)) : "null";
    }

    /** The label of a jump to {@code target}: none for the innermost loop. */
    String jump(JCTree target) {
        JCTree at = target instanceof JCLabeledStatement l && isLoop(l.body) ? l.body : target;
        if (!targets.isEmpty() && targets.getLast() == at && isLoop(at)) {
            return "null";
        }
        String base = target instanceof JCLabeledStatement l ? l.label.toString() : isLoop(at) ? "outer" : "done";
        for (int i = 0; i < targets.size(); i++) {
            if (targets.get(i) instanceof JCLabeledStatement l && l.body == at) {
                base = l.label.toString();
            }
        }
        String name = base;
        return Json.string(labels.computeIfAbsent(at, t -> fresh("'" + name)));
    }

    static boolean isLoop(JCTree t) {
        return t instanceof JCForLoop || t instanceof JCWhileLoop || t instanceof JCDoWhileLoop || t instanceof JCEnhancedForLoop;
    }

    List<String> loopBody(JCTree loop, JCStatement body) {
        targets.add(loop);
        List<String> out = body(body);
        targets.removeLast();
        return out;
    }

    String statement(JCStatement s) {
        switch (s) {
            case JCExpressionStatement e:
                return expressionStatement(e);
            case JCVariableDecl v: {
                if (v.init != null && TreeInfo.skipParens(v.init) instanceof JCMethodInvocation m
                        && TreeInfo.symbol(m.meth) instanceof MethodSymbol made && "iter".equals(JavaOps.operation(made))
                        && all.ours(v.type.tsym)) {
                    // The library's own iterator, where the program has some of its own, too.
                    walkers.add(v.sym);
                    return stmt(v, Json.node("Let", "name", Json.string(declare(v.sym)), "ty", walker(v.type), "init", value(v.init)));
                }
                String init = v.init == null ? "null" : value(v.init, v.type);
                return stmt(v, Json.node("Let", "name", Json.string(declare(v.sym)), "ty", type(v.type), "init", init));
            }
            case JCIf i:
                if (certain(i.cond) instanceof Boolean yes) {
                    List<String> then = yes ? body(i.thenpart) : body(i.elsepart);
                    return stmt(i, Json.tuple("Block", Json.list(then)));
                }
                return stmt(i, Json.node("If", "c", value(TreeInfo.skipParens(i.cond)), "t", Json.list(body(i.thenpart)), "e",
                        Json.list(body(i.elsepart))));
            case JCWhileLoop w: {
                String cond = value(TreeInfo.skipParens(w.cond));
                List<String> body = loopBody(w, w.body);
                return loop(w, w, cond, List.of(), body, false);
            }
            case JCDoWhileLoop w: {
                List<String> body = loopBody(w, w.body);
                return loop(w, w, value(TreeInfo.skipParens(w.cond)), List.of(), body, true);
            }
            case JCForLoop f: {
                List<String> out = new ArrayList<>(statements(f.init));
                String cond = f.cond == null ? null : value(f.cond);
                List<String> update = statements(f.step);
                List<String> body = loopBody(f, f.body);
                out.add(loop(f, f, cond, update, body, false));
                return out.size() == 1 ? out.get(0) : stmt(f, Json.tuple("Block", Json.list(out)));
            }
            case JCEnhancedForLoop f:
                return forEach(f);
            case JCReturn r:
                return stmt(r, Json.tuple("Return", r.expr == null ? "null" : value(r.expr, result)));
            case JCBreak b:
                return stmt(b, Json.tuple("Break", jump(b.target)));
            case JCContinue c:
                return stmt(c, Json.tuple("Continue", jump(c.target)));
            case JCYield y:
                return stmt(y, Json.tuple("Yield", value(y.value, yields.getLast())));
            case JCThrow t when t.expr.type.hasTag(TypeTag.BOT): {
                Type missing = JavaFrontend.elements.getTypeElement("java.lang.NullPointerException").type;
                return stmt(t, Json.tuple("Throw", expr(type(missing), t, Json.node("New", "ctor", "\"library\"", "args", "[]"))));
            }
            case JCThrow t:
                return stmt(t, Json.tuple("Throw", needed(value(t.expr), t.expr)));
            case JCBlock b:
                return stmt(b, Json.tuple("Block", Json.list(statements(b.stats))));
            case JCLabeledStatement l: {
                if (isLoop(l.body)) {
                    targets.add(l);
                    String loop = statement(l.body);
                    targets.removeLast();
                    return loop;
                }
                targets.add(l);
                List<String> body = body(l.body);
                targets.removeLast();
                return stmt(l, Json.node("Labeled", "label", label(l), "body", Json.list(body)));
            }
            case JCSwitch w: {
                targets.add(w);
                String m = match(w, w.selector, w.cases, null);
                targets.removeLast();
                String text = stmt(w, Json.tuple("Expr", m));
                return labels.containsKey(w) ? stmt(w, Json.node("Labeled", "label", label(w), "body", Json.list(List.of(text)))) : text;
            }
            case JCTry t:
                return attempt(t);
            case JCSkip k:
                return null;
            case JCAssert a:
                return null;
            case JCClassDecl c:
                return null;
            case JCSynchronized y: {
                // One thread needs no lock, but the object has to be there. Which statements go
                // together says the first of them.
                List<String> body = new ArrayList<>();
                if (Library.threads) {
                    body.add(mark(y));
                }
                JCExpression lock = TreeInfo.skipParens(y.lock);
                boolean there = lock instanceof JCFieldAccess a && a.name.contentEquals("class")
                        || TreeInfo.name(lock) != null && TreeInfo.name(lock).contentEquals("this")
                        || TreeInfo.symbol(lock) instanceof VarSymbol v && v.owner.kind == Kind.TYP && (v.flags() & Flags.FINAL) != 0;
                if (!there) {
                    body.add(stmt(y, Json.tuple("Expr", op("\"Void\"", y, "lock", List.of(needed(value(lock), lock))))));
                }
                body.addAll(statements(y.body.stats));
                return stmt(y, Json.tuple("Block", Json.list(body)));
            }
            default:
                return stmt(s, Json.tuple("Expr", unsupported(s, "the statement " + s.getKind())));
        }
    }

    /** {@code Arrays.setAll(a, i -> ..)}: the loop that it is. */
    private String fill(JCTree at, JCExpression array, JCLambda each, JCExpression value) {
        Type count = JavaFrontend.symbols.intType;
        VarSymbol index = each.params.head.sym;
        String name = Json.string(declare(index));
        String i = expr(type(count), at, Json.tuple("Local", name));
        String things = value(array);
        Type element = ((ArrayType) array.type).elemtype;
        String cond = expr("\"Bool\"", at, Json.node("Binary", "op", "\"Lt\"", "l", i, "r", op(count, at, "array.len", List.of(things))));
        String step = expr(type(count), at, Json.node("Update", "target", i, "op", "\"Add\"", "value", literal(1, count, at), "at",
                type(count), "post", "true"));
        List<String> outer = before;
        before = new ArrayList<>();
        String to = expr(type(element), at, Json.node("Index", "array", things, "index", i));
        String set = stmt(value, Json.tuple("Expr", expr(type(element), at, Json.node("Assign", "target", to, "value", value(value, element)))));
        List<String> body = new ArrayList<>(before);
        body.add(set);
        before = outer;
        return stmt(at, Json.tuple("Block", Json.list(List.of(
                stmt(at, Json.node("Let", "name", name, "ty", type(count), "init", literal(0, count, at))),
                loop(at, at, cond, List.of(stmt(at, Json.tuple("Expr", step))), body, false)))));
    }

    /** Whether it is {@code Character.toChars(code, characters, i)}. */
    private boolean putsCharacter(JCMethodInvocation m) {
        return m.args.size() == 3 && TreeInfo.name(m.meth) != null && TreeInfo.name(m.meth).contentEquals("toChars")
                && TreeInfo.symbol(m.meth) instanceof MethodSymbol put && !all.ours(put.owner);
    }

    /** Puts the character there that has the number, which is a whole one here. */
    private String putCharacter(JCMethodInvocation m) {
        String c = op(JavaFrontend.symbols.charType, m, "char.of_code", List.of(value(m.args.head, JavaFrontend.symbols.intType)));
        String at = value(m.args.get(2), JavaFrontend.symbols.intType);
        String place = expr("\"Char\"", m, Json.node("Index", "array", needed(value(m.args.get(1)), m.args.get(1)), "index", at));
        return stmt(m, Json.tuple("Expr", expr("\"Char\"", m, Json.node("Assign", "target", place, "value", c))));
    }

    String expressionStatement(JCExpressionStatement s) {
        if (s.expr instanceof JCMethodInvocation m && TreeInfo.symbol(m.meth) instanceof MethodSymbol set && set.name.contentEquals("setAll")
                && set.owner.getQualifiedName().contentEquals("java.util.Arrays") && LibraryCalls.filled(m.args)
                && m.args.last() instanceof JCLambda each && each.body instanceof JCExpression value) {
            return fill(s, m.args.head, each, value);
        }
        if (s.expr instanceof JCMethodInvocation m && putsCharacter(m)) {
            return putCharacter(m);
        }
        if (s.expr instanceof JCMethodInvocation m && TreeInfo.name(m.meth) != null) {
            boolean isThis = TreeInfo.name(m.meth).contentEquals("this");
            if (isThis || TreeInfo.name(m.meth).contentEquals("super")) {
                if (!(TreeInfo.symbol(m.meth) instanceof MethodSymbol ctor)) {
                    return stmt(s, Json.tuple("Expr", unsupported(m, "a class that is missing")));
                }
                ClassSymbol c = (ClassSymbol) ctor.owner;
                List<String> args = new ArrayList<>();
                if (all.classes.containsKey(c)) {
                    if (isThis) {
                        args.addAll(ownHidden(m));
                    } else {
                        args.addAll(hidden(c, m.meth instanceof JCFieldAccess a ? a.selected : null, m));
                    }
                    args.addAll(arguments(m.args, TreeInfo.symbol(m.meth), m.meth.type, m.varargsElement, m));
                } else {
                    m.args.forEach(a -> args.add(value(a)));
                }
                if (!all.classes.containsKey(c) && !Lowering.isException(c.type)) {
                    return null;
                }
                String on = isThis ? type(self.type) : type(JavaFrontend.types.supertype(self.type));
                return stmt(s, Json.node("Construct", "on", on, "ctor",
                        all.classes.containsKey(c) ? Json.string(all.methodName(ctor)) : "\"library\"", "args", Json.list(args)));
            }
        }
        if (s.expr instanceof JCMethodInvocation m && m.meth instanceof JCFieldAccess on && TreeInfo.symbol(m.meth) instanceof MethodSymbol f
                && f.owner.getQualifiedName().contentEquals("java.lang.Iterable") && f.name.contentEquals("forEach")
                && all.ours(on.selected.type.tsym)) {
            // `things.forEach(use)`, for an Iterable of the program: its iterator, walked.
            Type used = m.meth.type.getParameterTypes().head;
            String use = value(m.args.head, used);
            String thing = fresh(TreeInfo.skipParens(m.args.head) instanceof JCLambda l ? l.params.head.name.toString() : "it");
            return walk(s, on.selected, (element, next) -> List.of(
                    stmt(s, Json.node("Let", "name", Json.string(thing), "ty", type(element), "init", next)),
                    stmt(s, Json.tuple("Expr", op("\"Void\"", s, "call", List.of(use,
                            expr(type(element), s, Json.tuple("Local", Json.string(thing)))))))));
        }
        return stmt(s, Json.tuple("Expr", value(s.expr)));
    }

    List<String> ownHidden(JCTree at) {
        List<String> out = new ArrayList<>();
        for (String name : hiddenNames()) {
            out.add(expr(hiddenType(name), at, Json.tuple("Local", Json.string(name))));
        }
        return out;
    }

    /** The hidden parameters that the class has fields for: a class above may have them already. */
    List<String> ownFields(ClassSymbol c) {
        List<String> out = new ArrayList<>();
        if (all.usesOuter(c) && keeper(c, null) == c) {
            out.add(outer(c));
        }
        all.captures(c).stream().filter(v -> keeper(c, v) == c).forEach(v -> out.add(v.name.toString()));
        return out;
    }

    List<String> hiddenNames() {
        List<String> out = new ArrayList<>();
        if (all.usesOuter(self)) {
            out.add(outer(self));
        }
        all.captures(self).forEach(v -> out.add(v.name.toString()));
        return out;
    }

    String hiddenType(String name) {
        return hiddenType(self, name);
    }

    private String hiddenType(ClassSymbol c, String name) {
        if (all.usesOuter(c) && name.equals(outer(c))) {
            return type(Lowering.enclosingClass(c).type);
        }
        return all.captures(c).stream().filter(v -> v.name.contentEquals(name)).map(v -> type(v.type)).findFirst().orElseThrow();
    }

    /** The loop over a class of the program that is an Iterable; {@code body} gets the type and the value of each element. */
    String walk(JCTree at, JCExpression over, java.util.function.BiFunction<Type, String, List<String>> body) {
        Type t = over.type;
        Type iterable = all.collected(t) != null ? all.collected(t)
                : JavaFrontend.types.asSuper(t, JavaFrontend.elements.getTypeElement("java.lang.Iterable"));
        Type element = iterable.isRaw() ? JavaFrontend.symbols.objectType : iterable.getTypeArguments().head;
        Type iterator = JavaFrontend.types.memberType(iterable, member(iterable.tsym, "iterator")).getReturnType();
        String it = fresh("iterator");
        String local = expr(type(iterator), at, Json.tuple("Local", Json.string(it)));
        String make = invoke(at, member(iterable.tsym, "iterator"), member(iterable.tsym, "iterator").type, needed(value(over), over), t, null,
                List.of(), null, iterator, false);
        String more = invoke(at, member(iterator.tsym, "hasNext"), member(iterator.tsym, "hasNext").type, local, iterator, null,
                List.of(), null, JavaFrontend.symbols.booleanType, false);
        String next = invoke(at, member(iterator.tsym, "next"), member(iterator.tsym, "next").type, local, iterator, null,
                List.of(), null, element, false);
        return stmt(at, Json.tuple("Block", Json.list(List.of(
                stmt(at, Json.node("Let", "name", Json.string(it), "ty", type(iterator), "init", make)),
                loop(at, at, more, List.of(), body.apply(element, next), false)))));
    }

    String forEach(JCEnhancedForLoop f) {
        Type t = f.expr.type;
        // Unless it has an iterator of its own.
        boolean list = listed(t) != null
                && member(listed(t).tsym, "iterator").implementation(t.tsym, JavaFrontend.types, true).owner == listed(t).tsym;
        if (all.ours(t.tsym) && !list) {
            return walk(f, f.expr, (element, next) -> {
                List<String> body = new ArrayList<>(List.of(stmt(f, Json.node("Let", "name", Json.string(declare(f.var.sym)), "ty",
                        type(f.var.type), "init", convert(next, element, f.var.type, f)))));
                body.addAll(loopBody(f, f.body));
                return body;
            });
        }
        String over = needed(value(f.expr), f.expr);
        if ("Lib:Json".equals(JavaOps.type(t.tsym.getQualifiedName().toString()))) {
            over = op(Json.tuple("List", DOCUMENT), f.expr, "json.array", List.of(over));
        }
        if (list) {
            over = items(over, t, f.expr);
        }
        if (t.tsym.getQualifiedName().contentEquals("java.nio.file.Path")) {
            over = op(Json.tuple("List", type(t)), f.expr, "path.names", List.of(over));
        }
        over = snapshot(over, t, f.expr);
        Type element = element(t);
        if (all.elements(element, f.var.type) != null) {
            // It is given as something else than what is in there.
            String each = fresh(f.var.name.toString());
            String given = expr(type(element), f, Json.tuple("Local", Json.string(each)));
            List<String> body = new ArrayList<>(List.of(stmt(f, Json.node("Let", "name", Json.string(declare(f.var.sym)), "ty",
                    type(f.var.type), "init", convert(given, element, f.var.type, f)))));
            body.addAll(loopBody(f, f.body));
            return stmt(f, Json.node("Each", "label", label(f), "name", Json.string(each), "ty", type(element), "over", over,
                    "body", Json.list(body)));
        }
        String name = declare(f.var.sym);
        List<String> body = loopBody(f, f.body);
        return stmt(f, Json.node("Each", "label", label(f), "name", Json.string(name), "ty", type(f.var.type), "over", over,
                "body", Json.list(body)));
    }

    /** What a loop over a value of the type gets; or null where nothing says that. */
    static Type element(Type t) {
        if (t.hasTag(TypeTag.ARRAY)) {
            return ((ArrayType) t).elemtype;
        }
        Type iterable = JavaFrontend.types.asSuper(t, JavaFrontend.elements.getTypeElement("java.lang.Iterable"));
        if (iterable == null || iterable.getTypeArguments().isEmpty()) {
            return null;
        }
        return JavaFrontend.types.cvarUpperBound(JavaFrontend.types.wildUpperBound(iterable.getTypeArguments().head));
    }

    /** A copy of what {@code over} gives, where that can be a list whose iterators do not see what is changed meanwhile. */
    String snapshot(String over, Type t, JCTree at) {
        Type elements = t.hasTag(TypeTag.ARRAY) ? null : JavaFrontend.types.asSuper(t, JavaFrontend.elements.getTypeElement("java.lang.Iterable"));
        if (elements == null || elements.getTypeArguments().isEmpty() || !all.reached.snapshots(t, elements.getTypeArguments().head)) {
            return over;
        }
        return op(Json.tuple("List", type(elements.getTypeArguments().head)), at, "list.copy", List.of(over));
    }

    static MethodSymbol member(Symbol type, String name) {
        for (Symbol s : type.members().getSymbols()) {
            if (s instanceof MethodSymbol m && s.name.contentEquals(name)) {
                return m;
            }
        }
        throw new NoSuchElementException(type + "." + name);
    }

    /** The method without parameters that an object of the type has by the name. */
    static MethodSymbol inherited(Type type, String name) {
        return JavaFrontend.types.closure(type).stream().flatMap(t -> StreamSupport.stream(t.tsym.members().getSymbols().spliterator(), false))
                .filter(s -> s instanceof MethodSymbol m && m.name.contentEquals(name) && m.params().isEmpty())
                .map(s -> (MethodSymbol) s).findFirst().orElseThrow();
    }

    /** What says more about the failure of a file than that there is one. */
    private static final Set<String> OF_FILES = Set.of("java.io.FileNotFoundException", "java.nio.file.NoSuchFileException",
            "java.nio.file.FileAlreadyExistsException", "java.nio.file.AccessDeniedException", "java.nio.file.DirectoryNotEmptyException",
            "java.nio.file.NotDirectoryException", "java.nio.file.FileSystemException");

    /** Whether what is tried can fail for what a file is or is not. */
    private boolean touchesFiles(JCTry t) {
        boolean[] found = {false};
        TreeScanner scanner = new TreeScanner() {
            private void see(Symbol called) {
                found[0] |= called instanceof MethodSymbol m && (called.owner.getQualifiedName().toString().startsWith("java.nio.file.")
                        || all.ours(called.owner)) && m.getThrownTypes().stream().anyMatch(x -> x.tsym.getQualifiedName().contentEquals("java.io.IOException"));
                found[0] |= called != null && called.owner.getQualifiedName().toString().startsWith("java.io.File");
            }

            @Override
            public void visitApply(JCMethodInvocation m) {
                see(TreeInfo.symbol(m.meth));
                super.visitApply(m);
            }

            @Override
            public void visitNewClass(JCNewClass n) {
                see(n.constructor);
                super.visitNewClass(n);
            }
        };
        scanner.scan(t.resources);
        scanner.scan(t.body);
        return found[0];
    }

    String attempt(JCTry t) {
        List<String> resources = new ArrayList<>();
        List<String> walked = new ArrayList<>();
        String closed = null;
        for (JCTree r : t.resources) {
            JCVariableDecl v = r instanceof JCVariableDecl d ? d : null;
            JCExpression made = v == null ? (JCExpression) r : v.init;
            Type type = v == null ? made.type : v.type;
            String init = value(made, type);
            // `try (reader)`: the innermost one is closed under the name that it has.
            boolean named = r == t.resources.last() && TreeInfo.skipParens(made) instanceof JCIdent i
                    && i.sym instanceof VarSymbol x && x.owner instanceof MethodSymbol;
            String name = v == null ? fresh("resource") : declare(v.sym);
            if (JavaOps.type(type.tsym.getQualifiedName().toString()) instanceof String core
                    && (core.endsWith("Stream") || core.equals("Str") || core.equals("Lib:Lines") || core.equals("List"))) {
                // What only goes over what is there already has nothing to close.
                walked.add(stmt(r, Json.node("Let", "name", Json.string(name), "ty", type(type), "init", init)));
                continue;
            }
            String local = named ? init : expr(type(type), r, Json.tuple("Local", Json.string(name)));
            MethodSymbol close = null;
            for (Type at : JavaFrontend.types.closure(type)) {
                for (Symbol s : at.tsym.members().getSymbols()) {
                    if (close == null && s instanceof MethodSymbol m && s.name.contentEquals("close") && m.params().isEmpty()) {
                        close = m;
                    }
                }
            }
            String closing = invoke(r, close, close.type, local, type, null, List.of(), null,
                    JavaFrontend.symbols.voidType, false);
            if (!(TreeInfo.skipParens(made) instanceof JCNewClass)) {
                // A resource that is missing is not closed.
                String there = expr("\"Bool\"", r, Json.node("Binary", "op", "\"Ne\"", "l", local, "r", expr("\"Null\"", r, "\"Null\"")));
                closing = op("\"Void\"", r, "close", List.of(closing, there));
            }
            if (named) {
                closed = stmt(r, Json.tuple("Expr", closing));
                continue;
            }
            resources.add(Json.object("name", Json.string(name), "ty", type(type), "init", init, "close", closing));
        }
        List<String> body = walked;
        body.addAll(statements(t.body.stats));
        if (closed != null) {
            body = List.of(stmt(t, Json.node("Try", "resources", "[]", "body", Json.list(body), "catches", "[]",
                    "finally", Json.list(List.of(closed)))));
        }
        List<String> catches = new ArrayList<>();
        for (JCCatch c : t.catchers) {
            if (Stream.of(c.param.type).anyMatch(k -> OF_FILES.contains(k.tsym.getQualifiedName().toString())) && touchesFiles(t)) {
                leftOut(c, "a handler for one kind of failure of files");
            }
            List<JCExpression> alternatives = c.param.vartype instanceof JCTypeUnion u ? u.alternatives : List.of(c.param.vartype);
            List<String> caught = new ArrayList<>();
            for (JCExpression a : alternatives) {
                if (a.type.tsym.getQualifiedName().contentEquals(JavaFrontend.CHANGED)) {
                    JavaFrontend.waiting.add(place(c));
                }
                type(a.type);
                caught.add(all.name((ClassSymbol) a.type.tsym));
            }
            String name = declare(c.param.sym);
            catches.add(Json.object("classes", Json.strings(caught), "name", Json.string(name), "ty", type(c.param.type), "body",
                    Json.list(statements(c.body.stats))));
        }
        List<String> last = t.finalizer == null ? List.of() : statements(t.finalizer.stats);
        return stmt(t, Json.node("Try", "resources", Json.list(resources), "body", Json.list(body), "catches",
                Json.list(catches), "finally", Json.list(last)));
    }

    // ---- switch

    final List<Type> yields = new ArrayList<>();

    String pattern(JCTree label, Type subject) {
        return switch (label) {
            case JCDefaultCaseLabel d -> "\"Default\"";
            case JCConstantCaseLabel c -> {
                JCExpression e = TreeInfo.skipParens(c.expr);
                if (e.type.hasTag(TypeTag.BOT)) {
                    yield "\"Null\"";
                }
                if (e.type.constValue() == null || subject.tsym.isEnum()) {
                    yield Json.tuple("Const", value(e));
                }
                String literal = literal(e.type.constValue(), subject.isPrimitive() || isString(subject) ? subject
                        : JavaFrontend.types.unboxedType(subject), e);
                // The program has a name for it.
                boolean named = TreeInfo.symbol(e) instanceof VarSymbol v && v.owner instanceof ClassSymbol of && all.ours(of);
                yield Json.tuple("Const", named ? op(e.type, e, "label", List.of(literal, value(e))) : literal);
            }
            case JCPatternCaseLabel p -> pattern(p.pat, subject);
            case JCBindingPattern b -> Json.node("Type", "class", type(b.var.type), "bind",
                    b.var.name.isEmpty() ? "null" : Json.string(declare(b.var.sym)));
            case JCRecordPattern r -> {
                List<String> subs = new ArrayList<>();
                List<String> names = new ArrayList<>();
                List<Type> parts = new ArrayList<>();
                for (RecordComponent c : ((ClassSymbol) r.type.tsym).getRecordComponents()) {
                    names.add(c.name.toString());
                    parts.add(JavaFrontend.types.memberType(r.type, c));
                }
                for (int i = 0; i < r.nested.size(); i++) {
                    subs.add(pattern(r.nested.get(i), parts.get(i)));
                }
                yield Json.node("Record", "class", type(r.type), "fields", Json.strings(names), "subs", Json.list(subs));
            }
            case JCAnyPattern a -> "\"Default\"";
            default -> {
                if (!JavaFrontend.strict) {
                    throw new Open("the case label " + label);
                }
                unsupported(label, "the case label " + label);
                yield "\"Default\"";
            }
        };
    }

    boolean endsInJump(List<JCStatement> body) {
        if (body.isEmpty()) {
            return false;
        }
        return switch (body.get(body.size() - 1)) {
            case JCBreak b -> true;
            case JCContinue c -> true;
            case JCReturn r -> true;
            case JCThrow t -> true;
            case JCYield y -> true;
            case JCBlock b -> endsInJump(b.stats);
            case JCSynchronized y -> endsInJump(y.body.stats);
            case JCIf i -> i.elsepart != null && endsInJump(List.of(i.thenpart)) && endsInJump(List.of(i.elsepart));
            case JCTry t -> t.finalizer != null && endsInJump(t.finalizer.stats)
                    || endsInJump(t.body.stats) && t.catchers.stream().allMatch(c -> endsInJump(c.body.stats));
            case JCWhileLoop w -> w.cond.type.isTrue();
            default -> false;
        };
    }

    String match(JCTree at, JCExpression selector, List<JCCase> cases, Type type) {
        String subject = value(TreeInfo.skipParens(selector));
        boolean missing = false;
        for (JCCase c : cases) {
            for (JCCaseLabel l : c.labels) {
                missing |= l instanceof JCConstantCaseLabel k && k.expr.type.hasTag(TypeTag.BOT);
            }
        }
        if (!missing) {
            subject = needed(subject, selector);
        }
        Type on = TreeInfo.skipParens(selector).type;
        if (type != null) {
            yields.add(type);
        }
        List<String> arms = new ArrayList<>();
        String rest = null;
        List<String> patterns = new ArrayList<>();
        for (int i = 0; i < cases.size(); i++) {
            JCCase c = cases.get(i);
            c.labels.forEach(l -> patterns.add(pattern(l, on)));
            String guard = c.guard == null ? "null" : value(c.guard);
            boolean arrow = c.caseKind == CaseTree.CaseKind.RULE;
            if (!arrow && c.stats.isEmpty() && i + 1 < cases.size()) {
                continue;
            }
            // Where a group falls through, it runs the groups after it up to a jump.
            List<JCStatement> body = new ArrayList<>(c.stats);
            for (int j = i + 1; !arrow && j < cases.size() && !endsInJump(body); j++) {
                body.addAll(cases.get(j).stats);
            }
            if (!body.isEmpty() && body.getLast() instanceof JCBreak b && b.target == at) {
                body.removeLast();
            } else if (body.size() == 1 && body.get(0) instanceof JCBlock k && !k.stats.isEmpty()
                    && k.stats.last() instanceof JCBreak b && b.target == at) {
                body = new ArrayList<>(k.stats);
                body.removeLast();
            }
            // A case with a colon also sees the locals that those before it declare.
            for (int j = i - 1; !arrow && j >= 0; j--) {
                for (JCStatement s : cases.get(j).stats) {
                    if (s instanceof JCVariableDecl v && !body.contains(v)
                            && body.stream().anyMatch(b -> mentions(b, Set.of(v.sym)))) {
                        body.addFirst(JavaFrontend.maker.at(v.pos).VarDef(v.sym, null));
                    }
                }
            }
            String arm = Json.object("pats", Json.list(patterns), "guard", guard, "body", Json.list(statements(body)));
            // The default is for what no case has, those after it too.
            if (patterns.contains("\"Default\"")) {
                rest = arm;
            } else {
                arms.add(arm);
            }
            patterns.clear();
        }
        if (!patterns.isEmpty()) {
            arms.add(Json.object("pats", Json.list(patterns), "guard", "null", "body", "[]"));
        }
        if (rest != null) {
            arms.add(rest);
        }
        if (type != null) {
            yields.removeLast();
        }
        return expr(type == null ? "\"Void\"" : type(type), at, Json.node("Match", "subject", subject, "arms", Json.list(arms)));
    }

    // ---- the class

    String param(String name, String type) {
        return Json.object("name", Json.string(name), "ty", type);
    }

    String method(String name, String shortName, String kind, List<String> params, String ret, List<String> body, List<String> tparams, int line) {
        String method = Json.object("name", Json.string(name), "short", Json.string(shortName), "kind", Json.string(kind), "params",
                Json.list(params), "ret", ret, "body", body == null ? "null" : Json.list(body), "tparams", Json.strings(tparams),
                "tests", Json.list(tests), "line", Integer.toString(line));
        tests.clear();
        return method;
    }

    void reset() {
        tests.clear();
        kept.clear();
        locals.clear();
        used.clear();
        labels.clear();
        targets.clear();
        before = new ArrayList<>();
    }

    String fieldOf(JCVariableDecl v, String init, boolean isFinal) {
        return fieldOf(v, init, isFinal, 0);
    }

    /** The field, and how many statements of the class's initializer blocks run before its first value. */
    String fieldOf(JCVariableDecl v, String init, boolean isFinal, int at) {
        return Json.object("name", Json.string(v.name.toString()), "ty", type(v.type), "static", v.sym.isStatic() ? "true" : "false",
                "final", isFinal ? "true" : "false", "init", init == null ? "null" : init, "at", Integer.toString(at));
    }

    /** What a static has before it gets its first value: a zero, or nothing. */
    String zero(JCVariableDecl v) {
        return v.type.isPrimitive() ? literal(0, v.type, v) : null;
    }

    static boolean mentions(JCTree code, Set<? extends Symbol> what) {
        boolean[] found = {false};
        new com.sun.tools.javac.tree.TreeScanner() {
            @Override
            public void visitIdent(JCIdent id) {
                found[0] |= what.contains(id.sym);
            }

            @Override
            public void visitSelect(JCFieldAccess s) {
                super.visitSelect(s);
                found[0] |= what.contains(s.sym);
            }
        }.scan(code);
        return found[0];
    }

    /** The static of this class that {@code X = ...;} gives a value to, or null. */
    VarSymbol given(JCStatement s) {
        return s instanceof JCExpressionStatement e && e.expr instanceof JCAssign a && TreeInfo.symbol(a.lhs) instanceof VarSymbol v
                && v.isStatic() && v.owner == self ? v : null;
    }

    /**
     * The statics with their first values, from top to bottom. A static block becomes the first
     * values of the statics that it sets where that is all it does, else a method that Core calls
     * at its place: a static of no type.
     */
    void statics(List<String> fields, List<String> methods) {
        boolean runs = all.reached.initialized.contains(self);
        boolean late = all.statics.late(self);
        if (runs && !late && self != all.start && all.start != null && all.statics.seen(self) != null) {
            leftOut(tree, "the static code of " + self + ", which " + all.statics.seen(self) + ": when it runs can be seen");
        }
        // The statics that have no value yet, and those among them that some code has named.
        Map<VarSymbol, JCVariableDecl> open = new LinkedHashMap<>();
        List<JCTree> passed = new ArrayList<>();
        // From the first code of the main class on that can be seen, all runs in its order.
        List<String> code = late ? new ArrayList<>() : null;
        for (JCTree def : tree.defs) {
            here = def;
            if (def instanceof JCVariableDecl v && v.sym.isStatic() && (v.sym.flags() & Flags.ENUM) == 0) {
                boolean seen = v.init != null && (late || self == all.start) && all.statics.seen(self, v) != null;
                if (!seen && !all.reached.uses(v.sym) || broken(v)) {
                    continue;
                }
                if (v.init == null) {
                    open.put(v.sym, v);
                    continue;
                }
                reset();
                if (seen && code == null) {
                    code = new ArrayList<>();
                }
                if (code != null && v.init.type.constValue() == null && !StaticCode.function(v.init)) {
                    String value = value(v.init, v.type);
                    code.addAll(before);
                    code.add(assignStatic(v, value));
                    fields.add(fieldOf(v, zero(v), false));
                    continue;
                }
                passed.add(v.init);
                fields.add(fieldOf(v, whole(v.init, v.type, methods), (v.sym.flags() & Flags.FINAL) != 0));
            } else if (def instanceof JCBlock b && b.isStatic() && runs && !broken(b)) {
                if (code == null && self == all.start && all.statics.seen(self, b) != null) {
                    code = new ArrayList<>();
                }
                List<JCStatement> rest = new ArrayList<>(b.stats);
                while (code == null && !rest.isEmpty() && given(rest.get(0)) instanceof VarSymbol v && open.containsKey(v)
                        && passed.stream().noneMatch(p -> mentions(p, Set.of(v)))
                        && !mentions(((JCAssign) ((JCExpressionStatement) rest.get(0)).expr).rhs, Set.of(v))) {
                    reset();
                    JCExpression value = ((JCAssign) ((JCExpressionStatement) rest.remove(0)).expr).rhs;
                    passed.add(value);
                    fields.add(fieldOf(open.remove(v), whole(value, v.type, methods), assignedOnce(v)));
                }
                if (rest.isEmpty()) {
                    continue;
                }
                reset();
                JCStatement last = rest.getLast();
                VarSymbol v = given(last);
                boolean one = code == null && v != null && open.containsKey(v)
                        && rest.stream().allMatch(s -> s == last || !mentions(s, Set.of(v)))
                        && !mentions(((JCAssign) ((JCExpressionStatement) last).expr).rhs, Set.of(v))
                        && passed.stream().noneMatch(p -> mentions(p, Set.of(v)));
                Set<Symbol> own = new HashSet<>();
                rest.stream().filter(JCVariableDecl.class::isInstance).forEach(d -> own.add(((JCVariableDecl) d).sym));
                // What comes before it fills another static, and says nothing of this one's value.
                boolean apart = one && rest.size() > 1 && !mentions(((JCAssign) ((JCExpressionStatement) last).expr).rhs, own);
                List<String> body = statements(one ? rest.subList(0, rest.size() - 1) : rest);
                passed.add(b);
                if (apart) {
                    fields.add(codeField(prepared(b, "\"Void\"", body, methods)));
                    reset();
                    fields.add(fieldOf(open.remove(v), whole(((JCAssign) ((JCExpressionStatement) last).expr).rhs, v.type, methods), assignedOnce(v)));
                } else if (code != null) {
                    code.add(stmt(b, Json.tuple("Block", Json.list(body))));
                } else if (one) {
                    JCExpression value = ((JCAssign) ((JCExpressionStatement) last).expr).rhs;
                    List<String> outer = before;
                    before = new ArrayList<>();
                    String result = value(value, v.type);
                    body.addAll(before);
                    before = outer;
                    body.add(stmt(last, Json.tuple("Return", result)));
                    fields.add(fieldOf(open.remove(v), prepared(b, type(v.type), body, methods), assignedOnce(v)));
                } else {
                    fields.addAll(0, takeOpen(open));
                    fields.add(codeField(prepared(b, "\"Void\"", body, methods)));
                }
            }
        }
        fields.addAll(0, takeOpen(open));
        if (late) {
            starts(code, fields, methods);
        } else if (code != null) {
            fields.add(codeField(prepared(tree, "\"Void\"", code, methods)));
        }
    }

    /** The call of a static method that the front end adds to a class, such as {@code <start>}. */
    String added(ClassSymbol c, String name, String type, List<String> args, JCTree at) {
        return expr(type, at, Json.node("Call", "class", Json.string(all.name(c)), "on", "null", "method", Json.string(name), "recv",
                "null", "args", Json.list(args), "direct", "false", "targs", "[]"));
    }

    /**
     * The methods of a class whose static code runs at its first use: one that runs it once, and one
     * for each constructor and static field, which outside code uses in their place.
     */
    void starts(List<String> code, List<String> fields, List<String> methods) {
        here = tree;
        String started = expr("\"Bool\"", tree, Json.node("Static", "class", Json.string(all.name(self)), "name", "\"<started>\""));
        fields.add(Json.object("name", "\"<started>\"", "ty", "\"Bool\"", "static", "true", "final", "false", "init",
                expr("\"Bool\"", tree, Json.tuple("Bool", "false"))));
        List<String> body = new ArrayList<>();
        body.add(stmt(tree, Json.node("If", "c", started, "t", Json.list(List.of(stmt(tree, Json.tuple("Return", "null")))), "e", "[]")));
        body.add(stmt(tree, Json.tuple("Expr", expr("\"Bool\"", tree, Json.node("Assign", "target", started, "value",
                expr("\"Bool\"", tree, Json.tuple("Bool", "true")))))));
        if (JavaFrontend.types.supertype(self.type).tsym instanceof ClassSymbol s && all.statics.late(s)) {
            body.add(stmt(tree, Json.tuple("Expr", added(s, "<start>", "\"Void\"", List.of(), tree))));
        }
        body.addAll(code);
        methods.add(method("<start>", "start", "Static", List.of(), "\"Void\"", body, List.of(), line(tree)));
        String start = stmt(tree, Json.tuple("Expr", added(self, "<start>", "\"Void\"", List.of(), tree)));
        for (JCTree def : tree.defs) {
            if (def instanceof JCVariableDecl v && v.sym.isStatic() && v.sym.getConstValue() == null && all.reached.uses(v.sym)) {
                String value = expr(type(v.type), v, Json.node("Static", "class", Json.string(all.name(self)), "name", Json.string(v.name.toString())));
                methods.add(method("<get " + v.name + ">", "get_" + v.name, "Static", List.of(), type(v.type),
                        List.of(start, stmt(v, Json.tuple("Return", value))), List.of(), line(v)));
            } else if (def instanceof JCMethodDecl m && m.sym.isConstructor() && all.reached.runs(m.sym)) {
                reset();
                List<String> params = new ArrayList<>();
                List<String> args = new ArrayList<>();
                for (String h : hiddenNames()) {
                    used.merge(h, 1, Integer::sum);
                    params.add(param(h, hiddenType(h)));
                    args.add(expr(hiddenType(h), m, Json.tuple("Local", Json.string(h))));
                }
                for (JCVariableDecl p : m.params) {
                    String name = declare(p.sym);
                    params.add(param(name, type(p.type)));
                    args.add(expr(type(p.type), m, Json.tuple("Local", Json.string(name))));
                }
                String made = expr(type(self.type), m, Json.node("New", "ctor", Json.string(all.methodName(m.sym)), "args", Json.list(args)));
                methods.add(method("<make>" + all.methodName(m.sym), "make", "Static", params, type(self.type),
                        List.of(start, stmt(m, Json.tuple("Return", made))), List.of(), line(m)));
            }
        }
    }

    List<String> takeOpen(Map<VarSymbol, JCVariableDecl> open) {
        List<String> out = open.values().stream().map(v -> fieldOf(v, zero(v), false)).toList();
        open.clear();
        return out;
    }

    /** Whether one assignment, in the static code, is all that gives the static a value. */
    static boolean assignedOnce(VarSymbol v) {
        return (v.flags() & Flags.FINAL) != 0;
    }

    int prepared;

    String codeField(String call) {
        return Json.object("name", Json.string("<static " + prepared + ">"), "ty", "\"Void\"", "static", "true", "final", "true", "init", call);
    }

    String assignStatic(JCVariableDecl v, String value) {
        String target = expr(type(v.type), v, Json.node("Static", "class", Json.string(all.name(self)), "name", Json.string(v.name.toString())));
        return stmt(v, Json.tuple("Expr", expr(type(v.type), v, Json.node("Assign", "target", target, "value", value))));
    }

    /** The call of a new static method with the code. */
    String prepared(JCTree at, String type, List<String> body, List<String> methods) {
        String name = "<static " + ++prepared + ">";
        methods.add(method(name, "prepare", "Static", List.of(), type, body, List.of(), line(at)));
        return expr(type, at, Json.node("Call", "class", Json.string(all.name(self)), "on", "null", "method", Json.string(name), "recv",
                "null", "args", "[]", "direct", "false", "targs", "[]"));
    }

    /** The first value of a static, in a method where the expression needs statements before it. */
    String whole(JCExpression e, Type type, List<String> methods) {
        String value = value(e, type);
        if (before.isEmpty()) {
            return value;
        }
        List<String> body = new ArrayList<>(before);
        body.add(stmt(e, Json.tuple("Return", value)));
        return prepared(e, type(type), body, methods);
    }

    String lower() {
        List<String> fields = new ArrayList<>();
        List<String> methods = new ArrayList<>();
        broken(tree);
        List<String> constants = new ArrayList<>();
        List<String> instanceCode = new ArrayList<>();
        boolean isEnum = self.isEnum();
        for (String h : ownFields(self)) {
            fields.add(Json.object("name", Json.string(h), "ty", hiddenType(h), "static", "false", "final", "true", "init", "null", "line", "0"));
        }
        for (JCTree def : tree.defs) {
            here = def;
            if (def instanceof JCVariableDecl v && v.sym.getKind() == javax.lang.model.element.ElementKind.ENUM_CONSTANT) {
                if (!all.reached.initialized.contains(self)) {
                    continue;
                }
                reset();
                JCNewClass n = (JCNewClass) v.init;
                constants.add(Json.object("name", Json.string(v.name.toString()), "class",
                        n.def == null ? "null" : Json.string(all.name(n.def.sym)), "ctor",
                        Json.string(all.methodName((MethodSymbol) (n.def == null ? n.constructor : superConstructor(n)))), "args",
                        Json.list(arguments(n.args, n.constructor, n.def == null ? n.constructorType : superConstructor(n).type, n.varargsElement, n))));
            } else if (def instanceof JCVariableDecl v && !v.sym.isStatic() && all.reached.uses(v.sym) && (error(v) != null || !broken(v))) {
                reset();
                String init = v.init == null ? null : error(v) != null ? unsupported(v.init, v.type, error(v)) : value(v.init, v.type);
                if (!before.isEmpty()) {
                    // What it takes to say it first is code of every constructor.
                    instanceCode.addAll(before);
                    String place = expr(type(v.type), v, Json.node("Field", "obj", self(v), "class",
                            Json.string(all.name(self)), "name", Json.string(v.name.toString())));
                    instanceCode.add(stmt(v, Json.tuple("Expr", expr(type(v.type), v, Json.node("Assign", "target", place, "value", init)))));
                    init = null;
                }
                fields.add(fieldOf(v, init, (v.sym.flags() & Flags.FINAL) != 0, instanceCode.size()));
            } else if (def instanceof JCBlock b && !b.isStatic() && all.reached.constructed.contains(self) && !broken(b)) {
                reset();
                instanceCode.addAll(statements(b.stats));
            }
        }
        statics(fields, methods);
        boolean constructed = false;
        for (JCTree def : tree.defs) {
            if (!(def instanceof JCMethodDecl m) || !all.reached.runs(m.sym) && (m.sym.isStatic() || !all.reached.named(m.sym))) {
                continue;
            }
            here = m;
            String error = error(m);
            if (error == null && broken(m)) {
                continue;
            }
            reset();
            boolean compact = (m.mods.flags & Flags.COMPACT_RECORD_CONSTRUCTOR) != 0;
            boolean generated = (m.mods.flags & (Flags.GENERATEDCONSTR | Flags.GENERATED_MEMBER)) != 0;
            if (generated && !m.sym.isConstructor()) {
                continue;
            }
            List<String> params = new ArrayList<>();
            List<String> body = new ArrayList<>();
            if (m.sym.isConstructor()) {
                constructed = true;
                for (String h : hiddenNames()) {
                    used.merge(h, 1, Integer::sum);
                    params.add(param(h, hiddenType(h)));
                }
            }
            for (int i = 0; i < m.params.size(); i++) {
                VarSymbol p = m.params.get(i).sym;
                params.add(param(self.name.isEmpty() ? declare(p, handedOn(m, i)) : declare(p), type(p.type)));
            }
            Type given = wider(m.sym);
            result = given != null ? given : m.sym.getReturnType();
            if (error != null) {
                body.add(stmt(m, Json.tuple("Expr", unsupported(m, error))));
            } else if (m.sym.isConstructor()) {
                List<JCStatement> code = m.body == null ? List.of() : m.body.stats;
                // What stands before `super(..)` runs before the fields get their values.
                int early = 0;
                boolean delegates = false;
                for (int i = 0; i < code.size() && early == 0; i++) {
                    String called = code.get(i) instanceof JCExpressionStatement x && x.expr instanceof JCMethodInvocation c
                            ? String.valueOf(TreeInfo.name(c.meth)) : "";
                    delegates = called.equals("this");
                    early = delegates || called.equals("super") ? i + 1 : 0;
                }
                if (!delegates) {
                    for (String h : ownFields(self)) {
                        body.add(assignField(h, hiddenType(h), h));
                    }
                }
                this.early = early > 0;
                List<String> first = statements(code.subList(0, early));
                this.early = false;
                List<String> then = statements(code.subList(early, code.size()));
                body.addAll(first);
                if (!delegates) {
                    body.add(stmt(m, "\"Fields\""));
                }
                body.addAll(then);
                if (self.isRecord() && (compact || generated)) {
                    // javac adds the assignments itself in some versions: ours go in only where it has not.
                    String text = String.join("", then);
                    for (JCVariableDecl p : m.params) {
                        if (!text.contains("\"name\":" + Json.string(p.name.toString()) + "}}},\"value\"") || compact) {
                            body.add(assignField(p.name.toString(), type(p.type), locals.get(p.sym)));
                        }
                    }
                }
            } else if (m.body != null) {
                // A version of the method that no object has is only its declaration.
                body = all.reached.runs(m.sym) ? statements(m.body.stats) : null;
                boolean one = m.body.stats.size() == 1
                        && (m.body.stats.head instanceof JCReturn || m.body.stats.head instanceof JCExpressionStatement);
                if (body != null && Library.threads && !one && (m.sym.flags() & Flags.SYNCHRONIZED) != 0) {
                    body.add(0, mark(m));
                }
                if (m.sym.isStatic() && all.statics.late(self)) {
                    body.add(0, stmt(m, Json.tuple("Expr", added(self, "<start>", "\"Void\"", List.of(), m))));
                }
            }
            String kind = m.sym.isConstructor() ? "Ctor" : m.sym.isStatic() ? "Static" : "Instance";
            List<String> tparams = m.typarams.stream().map(p -> variable(p.type)).toList();
            if (!m.sym.isConstructor() && m.sym.name.contentEquals("equals") && m.params.size() == 1) {
                // `equals(Object o)` is only ever asked about objects of the class's own family.
                params = List.of(param(locals.get(m.params.head.sym), type(self.type)));
            }
            methods.add(method(all.methodName(m.sym), m.name.toString(), kind, params,
                    m.sym.isConstructor() ? type(self.type) : type(result), m.body == null ? null : body, tparams, line(m)));
            if (all.listed(m.sym) instanceof MethodSymbol wide && all.reached.named(wide)) {
                reset();
                params = new ArrayList<>();
                List<String> args = new ArrayList<>();
                parameters(m.sym.type.getParameterTypes(), params, args, m);
                result = JavaFrontend.types.memberType(self.type, wide).getReturnType();
                String own = invoke(m, m.sym, m.sym.type, expr(type(self.type), m, "\"This\""), self.type, null, args, null, m.sym.getReturnType(), false);
                methods.add(method(all.methodName(wide), m.name.toString(), kind, params, type(result),
                        List.of(stmt(m, Json.tuple("Return", convert(own, m.sym.getReturnType(), result, m)))), tparams, line(m)));
            }
        }
        if (self.isRecord()) {
            // An accessor that javac makes up is a read of the field, except for who asks a supertype.
            for (RecordComponent c : self.getRecordComponents()) {
                if (c.accessor != null && isSynthetic(self, c.accessor) && all.reached.named(c.accessor)
                        && JavaFrontend.types.closure(self.type).stream().filter(t -> t.tsym != self).anyMatch(t ->
                        StreamSupport.stream(t.tsym.members().getSymbolsByName(c.name).spliterator(), false).anyMatch(
                                m -> m instanceof MethodSymbol o && c.accessor.overrides(o, self, JavaFrontend.types, false)))) {
                    String read = expr(type(c.type), tree, Json.node("Field", "obj", expr(type(self.type), tree, "\"This\""), "class",
                            Json.string(all.name(self)), "name", Json.string(c.name.toString())));
                    MethodSymbol wide = all.listed(c.accessor);
                    if (wide != null) {
                        read = convert(read, c.type, wide.getReturnType(), tree);
                    }
                    MethodSymbol asked = wide != null ? wide : c.accessor;
                    methods.add(method(all.methodName(asked), c.name.toString(), "Instance", List.of(), type(asked.getReturnType()),
                            List.of(stmt(tree, Json.tuple("Return", read))), List.of(), line(tree)));
                }
            }
        }
        if (self.isRecord() && methods.stream().noneMatch(m -> m.startsWith("{\"name\":\"toString/0\""))) {
            reset();
            methods.add(method("toString/0", "toString", "Instance", List.of(), "\"Str\"", List.of(recordText()), List.of(), line(tree)));
        }
        if (isEnum && !self.isAnonymous()) {
            for (String name : List.of("name", "ordinal")) {
                MethodSymbol asked = askedThroughInterface(name);
                if (asked != null) {
                    reset();
                    Type result = asked.type.getReturnType();
                    String value = op(result, tree, "enum." + name, List.of(self(tree)));
                    methods.add(method(all.methodName(asked), name, "Instance", List.of(), type(result),
                            List.of(stmt(tree, Json.tuple("Return", value))), List.of(), line(tree)));
                }
            }
        }
        for (Type i : JavaFrontend.types.interfaces(self.type)) {
            if (JavaOps.functional(i) == null || all.ours(i.tsym)) {
                continue;
            }
            MethodSymbol wanted = (MethodSymbol) JavaFrontend.types.findDescriptorSymbol(i.tsym);
            MethodSymbol does = wanted.implementation(self, JavaFrontend.types, true);
            if (does == null || !all.ours(does.owner)) {
                List<String> params = new ArrayList<>();
                parameters(descriptor(i).getParameterTypes(), params, new ArrayList<>(), tree);
                methods.add(method(wanted.name + "/" + params.size(), wanted.name.toString(), "Instance", params,
                        type(descriptor(i).getReturnType()), null, List.of(), line(tree)));
            }
        }
        if (!instanceCode.isEmpty()) {
            methods.add(method("<fields>", "<fields>", "Instance", List.of(), "\"Void\"", instanceCode, List.of(), line(tree)));
        }
        copies(methods);
        List<String> supers = new ArrayList<>();
        if (!self.isInterface() && !isEnum && !self.isRecord()) {
            Type s = JavaFrontend.types.supertype(self.type);
            if (all.ours(s.tsym) || Lowering.isException(s)) {
                supers.add(type(s));
            } else if (!s.tsym.getQualifiedName().contentEquals("java.lang.Object") && !isThread(s) && !isForked(s) && !self.isAnonymous()
                    && all.reached.created.contains(self) && (!s.tsym.getQualifiedName().contentEquals("java.lang.Number") || all.reached.knows(s))) {
                leftOut(tree, "a class that extends " + s.tsym.getQualifiedName());
            }
        }
        if (isEnum && self.isAnonymous()) {
            supers.add(type(JavaFrontend.types.supertype(self.type)));
        }
        for (Type i : JavaFrontend.types.interfaces(self.type)) {
            if (all.ours(i.tsym)) {
                supers.add(type(i));
            } else if (!i.tsym.getQualifiedName().contentEquals("java.lang.Comparable")
                    && !i.tsym.getQualifiedName().contentEquals("java.io.Serializable")
                    && !i.tsym.getQualifiedName().contentEquals("java.lang.Cloneable")
                    && !self.getQualifiedName().toString().startsWith(Library.PREFIX)
                    && !i.tsym.getQualifiedName().contentEquals("java.lang.CharSequence")
                    && !i.tsym.getQualifiedName().contentEquals("java.util.Map.Entry")
                    && JavaOps.functional(i) == null && all.reached.created.contains(self) && all.collected(self.type) == null
                    && all.reached.knows(i)) {
                leftOut(tree, "a class that implements " + i.tsym.getQualifiedName());
            }
        }
        String kind = Lowering.isException(self.type) ? "Exception" : isEnum && !self.isAnonymous() ? "Enum"
                : self.isInterface() ? "Interface" : self.isRecord() ? "Record" : "Class";
        return Json.object("name", Json.string(all.name(self)), "short", Json.string(all.shortName(self)), "kind",
                Json.string(kind), "params", Json.strings(variables(self).stream().map(ClassLowering::variable).toList()), "abstract",
                (self.flags() & (Flags.ABSTRACT | Flags.INTERFACE)) != 0 ? "true" : "false", "supers", Json.list(supers), "fields",
                Json.list(fields), "methods", Json.list(methods), "constants", Json.list(constants), "file",
                Json.string(all.unitOf.get(self).sourcefile.getName()));
    }

    /** The method without parameters that an interface of the enum declares and {@code Enum} itself has, if it is called. */
    MethodSymbol askedThroughInterface(String name) {
        for (Type t : JavaFrontend.types.closure(self.type)) {
            if (!all.ours(t.tsym) || !t.tsym.isInterface()) {
                continue;
            }
            for (Symbol s : t.tsym.members().getSymbolsByName(self.name.table.fromString(name))) {
                if (s instanceof MethodSymbol m && m.params().isEmpty() && !m.isStatic() && all.reached.named(m)) {
                    return m;
                }
            }
        }
        return null;
    }

    /** What a record says of itself: {@code return "Point[x=" + x + ", y=" + y + "]"}. */
    String recordText() {
        List<String> parts = new ArrayList<>();
        String before = all.shortName(self) + "[";
        for (RecordComponent c : self.getRecordComponents()) {
            parts.add(expr("\"Str\"", tree, Json.tuple("Str", Json.string(before + c.name + "="))));
            parts.add(expr(type(c.type), tree, Json.node("Field", "obj", self(tree), "class", Json.string(all.name(self)), "name",
                    Json.string(c.name.toString()))));
            before = ", ";
        }
        parts.add(expr("\"Str\"", tree, Json.tuple("Str", Json.string(parts.isEmpty() ? before + "]" : "]"))));
        return stmt(tree, Json.tuple("Return", expr("\"Str\"", tree, Json.tuple("Concat", Json.list(parts)))));
    }

    /** The constructor of the enum that a constant with a body calls. */
    MethodSymbol superConstructor(JCNewClass n) {
        for (JCTree def : n.def.defs) {
            if (def instanceof JCMethodDecl m && m.sym.isConstructor()) {
                JCExpressionStatement call = (JCExpressionStatement) m.body.stats.head;
                return (MethodSymbol) TreeInfo.symbol(((JCMethodInvocation) call.expr).meth);
            }
        }
        throw new NoSuchElementException("a constant's constructor");
    }

    String assignField(String field, String type, String local) {
        String target = expr(type, tree, Json.node("Field", "obj", self(tree), "class", Json.string(all.name(self)), "name", Json.string(field)));
        return stmt(tree, Json.tuple("Expr", expr(type, tree, Json.node("Assign", "target", target, "value",
                expr(type, tree, Json.tuple("Local", Json.string(local)))))));
    }
}
