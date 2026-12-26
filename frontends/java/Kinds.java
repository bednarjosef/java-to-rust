import com.sun.tools.javac.code.Flags;
import com.sun.tools.javac.code.Symbol;
import com.sun.tools.javac.code.Symbol.*;
import com.sun.tools.javac.code.Type;
import com.sun.tools.javac.code.TypeTag;
import com.sun.tools.javac.tree.JCTree;
import com.sun.tools.javac.tree.JCTree.*;
import com.sun.tools.javac.tree.TreeInfo;
import java.util.*;
import java.util.stream.Stream;

/**
 * Of which classes the values are that get to a variable, or out of a method: followed from where the
 * objects are made, through all code that can run. What the library is given counts as held by it, and
 * everything that it gives back can be any of that, or something of its own.
 *
 * <p>This is for tests such as {@code value instanceof Reader}, in programs where a {@code Reader}
 * never gets to {@code value}: what such a test guards cannot run. Strings, boxes, arrays and
 * exceptions are not followed.
 */
final class Kinds {
    /** A class that a value is of, or, for one from the library, perhaps a class below it. */
    private record Kind(ClassSymbol of, boolean below) {}

    /** A variable, the result of a method, or an expression that has several others as its value. */
    static final class Node {
        private final Set<Kind> kinds = new LinkedHashSet<>();
        private final Map<Node, Type> to = new LinkedHashMap<>();
        /** Whether it can be anything. */
        private boolean any;
    }

    /** The {@code T} of each {@code Class<T>} that gets a class of which only a class above is known. */
    private final Set<Symbol> loose = new HashSet<>();
    /** Those that a {@code Class<T>} is handed on as. */
    private final Map<Symbol, Set<Symbol>> handedOn = new HashMap<>();
    /** Whether the library ever gives one of its buffers as what it is. */
    private boolean buffers;
    private final Reachability reached;
    private final Map<Object, Node> nodes = new HashMap<>();
    /** What containers, arrays and the library's own code hold. */
    final Node held = new Node();
    /** What records compare by themselves: their parts, by the {@code equals} of these. */
    private final Node compared = new Node();
    private final Node unknown = new Node();
    /** The objects that a method of the class can run on. */
    private final Map<ClassSymbol, Node> selves = new HashMap<>();
    private final Set<ClassSymbol> objects = new LinkedHashSet<>();

    Kinds(Reachability reached) {
        this.reached = reached;
        unknown.any = true;
    }

    /** The node of a variable, a method's result or an expression. */
    Node node(Object of) {
        return nodes.computeIfAbsent(of, k -> new Node());
    }

    private Node self(ClassSymbol c) {
        return selves.computeIfAbsent(c, k -> {
            Node n = new Node();
            objects.stream().filter(o -> o.isSubClass(c, JavaFrontend.types)).forEach(o -> add(n, new Kind(o, false)));
            return n;
        });
    }

    /** Some code makes objects of the class. */
    void create(ClassSymbol c) {
        if (objects.add(c)) {
            selves.forEach((k, n) -> {
                if (c.isSubClass(k, JavaFrontend.types)) {
                    add(n, new Kind(c, false));
                }
            });
        }
    }

    /** The library gives a value of the type. */
    void give(Type type, Node to) {
        Type t = JavaFrontend.types.erasure(type);
        buffers |= t.tsym instanceof ClassSymbol c && buffer(c);
        if (t.hasTag(TypeTag.CLASS) && !reached.has(t.tsym) && !t.tsym.getQualifiedName().contentEquals("java.lang.Object")) {
            add(to, new Kind((ClassSymbol) t.tsym, true));
        }
    }

    void make(ClassSymbol c, Node to) {
        buffers |= buffer(c);
        add(to, new Kind(c, false));
    }

    private void add(Node n, Kind k) {
        if (n.kinds.add(k)) {
            n.to.forEach((to, filter) -> pass(k, to, filter));
        }
    }

    private void any(Node n) {
        if (!n.any) {
            n.any = true;
            n.to.keySet().forEach(this::any);
        }
    }

    private void pass(Kind k, Node to, Type filter) {
        if (filter == null || filter.tsym instanceof ClassSymbol c && can(k, c)) {
            add(to, k);
        }
    }

    /** Whether a value of the kind can be of the class. */
    private static boolean can(Kind k, ClassSymbol c) {
        var types = JavaFrontend.types;
        return k.of.isSubClass(c, types) || k.below && (c.isSubClass(k.of, types) || opened(c) && opened(k.of));
    }

    /** Whether the class is one of those that have relatives of many kinds: what is opened, written to and closed. */
    private static boolean opened(ClassSymbol c) {
        String name = c.packge().getQualifiedName().toString();
        return !name.equals("java.nio") && !name.equals("java.util.stream") && Stream.of("java.lang.AutoCloseable",
                "java.lang.Appendable", "java.lang.Readable", "java.io.Flushable")
                .anyMatch(n -> c.isSubClass(JavaFrontend.elements.getTypeElement(n), JavaFrontend.types));
    }

    /** What is in one node gets to the other, if it is of the type. */
    void flow(Node from, Node to, Type filter) {
        if (from == null || from == to) {
            return;
        }
        Type t = filter == null || !JavaFrontend.types.erasure(filter).hasTag(TypeTag.CLASS) ? null : JavaFrontend.types.erasure(filter);
        if (from.to.containsKey(to)) {
            if (from.to.get(to) == null || t != null && from.to.get(to).tsym == t.tsym) {
                return;
            }
            // Two ways between them: what the one lets through and what the other does.
            t = null;
        }
        from.to.put(to, t);
        for (Kind k : List.copyOf(from.kinds)) {
            pass(k, to, t);
        }
        if (from.any) {
            any(to);
        }
    }

    void flow(JCExpression from, Node to) {
        if (from != null) {
            flow(of(from), to, null);
        }
    }

    /** The node with the values of an expression, or null for one that has none to follow. */
    Node of(JCExpression e) {
        if (e.type == null || e.type.isPrimitiveOrVoid() || e.type.hasTag(TypeTag.BOT)) {
            return null;
        }
        return switch (e) {
            case JCParens p -> of(p.expr);
            case JCLiteral l -> null;
            case JCTypeCast c -> {
                Node to = node(c);
                handOn(c.expr.type, c.type);
                flow(of(c.expr), to, c.type);
                yield to;
            }
            case JCAssign a -> of(a.rhs);
            case JCAssignOp a -> null;
            case JCBinary b -> null;
            case JCConditional c -> {
                Node to = node(c);
                flow(of(c.truepart), to, null);
                flow(of(c.falsepart), to, null);
                yield to;
            }
            case JCSwitchExpression s -> node(s);
            case JCNewArray n -> null;
            case JCArrayAccess a -> held(a);
            case JCNewClass n -> {
                Node to = node(n);
                make(n.def != null ? n.def.sym : (ClassSymbol) n.type.tsym, to);
                yield to;
            }
            case JCLambda l -> lambda(l);
            case JCMemberReference r -> lambda(r);
            case JCIdent i when i.name.contentEquals("this") || i.name.contentEquals("super") -> self((ClassSymbol) i.type.tsym);
            case JCIdent i when i.sym instanceof VarSymbol v -> variable(v, i);
            case JCFieldAccess f when f.name.contentEquals("this") || f.name.contentEquals("super") -> self((ClassSymbol) f.type.tsym);
            case JCFieldAccess f when f.name.contentEquals("class") -> null;
            case JCFieldAccess f when f.sym instanceof VarSymbol v -> variable(v, f);
            case JCMethodInvocation m when TreeInfo.symbol(m.meth) instanceof MethodSymbol s -> called(m, (MethodSymbol) s.baseSymbol());
            default -> unknown;
        };
    }

    private Node lambda(JCExpression e) {
        Node to = node(e);
        make((ClassSymbol) e.type.tsym, to);
        return to;
    }

    /** What the library or an array gives back here. */
    private Node held(JCExpression e) {
        Node to = node(e);
        flow(held, to, e.type);
        return to;
    }

    private Node variable(VarSymbol named, JCExpression at) {
        VarSymbol v = (VarSymbol) named.baseSymbol();
        if (v.owner instanceof ClassSymbol && !reached.has(v.owner)) {
            Node to = held(at);
            give(v.type, to);
            return to;
        }
        return node(v);
    }

    /** Whether the library's method only gives back what it gets. */
    private static boolean gives(MethodSymbol m) {
        return m.owner.getQualifiedName().contentEquals("java.util.Objects") && m.name.toString().startsWith("requireNonNull");
    }

    private Node called(JCMethodInvocation call, MethodSymbol m) {
        if (reached.has(m.owner)) {
            return result(m);
        }
        String name = m.name.toString();
        Node to = held(call);
        if (gives(m)) {
            to = node(new AbstractMap.SimpleEntry<>(call, name));
            for (JCExpression a : call.args) {
                flow(of(a), to, null);
            }
            return to;
        }
        if (name.equals("clone")) {
            flow(call.meth instanceof JCFieldAccess f ? of(f.selected) : self((ClassSymbol) m.owner), to, null);
        }
        if (m.isStatic() || m.getReturnType().tsym != m.owner) {
            give(call.type, to);
            give(m.getReturnType(), to);
        } else if (call.meth instanceof JCFieldAccess f) {
            // What gives its own kind gives itself, for all that is known: `out.append(..)`.
            flow(of(f.selected), to, null);
        } else {
            flow(self((ClassSymbol) m.owner), to, null);
        }
        return to;
    }

    /** What the program's method gives. */
    Node result(MethodSymbol m) {
        if (reached.declaration(m) == null && nodes.get(m) == null) {
            Symbol field = m.params().isEmpty() && ((ClassSymbol) m.owner).isRecord()
                    ? m.owner.members().findFirst(m.name, s -> s instanceof VarSymbol) : null;
            // `values()` and `valueOf(..)`, or an accessor of a record.
            flow(field != null ? node(field) : self((ClassSymbol) m.owner), node(m), null);
        }
        return node(m);
    }

    /** The arguments of a call get to the parameters. */
    void arguments(MethodSymbol m, List<JCExpression> args, boolean spread) {
        boolean own = reached.has(m.owner);
        for (int i = 0; i < args.size() && i < m.params().size(); i++) {
            handOn(args.get(i).type, m.params().get(i).type);
        }
        int fixed = spread ? m.params().size() - 1 : args.size();
        for (int i = 0; i < args.size(); i++) {
            if (i > 0 || !gives(m)) {
                flow(args.get(i), own && i < fixed && i < m.params().size() ? node(m.params().get(i)) : held);
            }
        }
        if (own && m.isConstructor() && ((ClassSymbol) m.owner).isRecord()) {
            components(m);
        }
    }

    /** {@code Class<T>} for a {@code T} that is {@code ? extends Node} can be a class below it. */
    private void handOn(Type from, Type to) {
        if (!ClassValues.is(from) || !ClassValues.is(to) || from.getTypeArguments().isEmpty() || to.getTypeArguments().isEmpty()
                || !to.getTypeArguments().head.hasTag(TypeTag.TYPEVAR) || ClassValues.open(to.getTypeArguments().head)) {
            return;
        }
        Type of = from.getTypeArguments().head;
        Symbol into = to.getTypeArguments().head.tsym;
        if (ClassValues.open(of)) {
            loose.add(into);
        } else if (of.hasTag(TypeTag.TYPEVAR)) {
            handedOn.computeIfAbsent(of.tsym, k -> new LinkedHashSet<>()).add(into);
        }
    }

    /** Whether a {@code Class<T>} of the program can be a class below {@code T}. */
    boolean loose(Type of) {
        if (!of.hasTag(TypeTag.TYPEVAR)) {
            return false;
        }
        Set<Symbol> all = new HashSet<>(loose);
        Deque<Symbol> work = new ArrayDeque<>(loose);
        while (!work.isEmpty()) {
            for (Symbol to : handedOn.getOrDefault(work.pop(), Set.of())) {
                if (all.add(to)) {
                    work.push(to);
                }
            }
        }
        return above(of.tsym).anyMatch(all::contains);
    }

    /** The variable, and what stands in its place in the classes and methods above. */
    private static Stream<Symbol> above(Symbol of) {
        Symbol owner = of.owner;
        ClassSymbol in = owner.enclClass();
        List<Symbol> all = new ArrayList<>(List.of(of));
        int i = owner.type.getTypeArguments().indexOf(of.type);
        for (Type t : JavaFrontend.types.closure(in.type)) {
            if (owner instanceof MethodSymbol m && t.tsym != in) {
                for (Symbol other : t.tsym.members().getSymbolsByName(m.name)) {
                    if (other instanceof MethodSymbol o && m.overrides(o, in, JavaFrontend.types, false) && i < o.type.getTypeArguments().size()) {
                        all.add(o.type.getTypeArguments().get(i).tsym);
                    }
                }
            } else if (owner == in && t.tsym.type.getTypeArguments().size() == t.getTypeArguments().size()) {
                for (int j = 0; j < t.getTypeArguments().size(); j++) {
                    if (t.getTypeArguments().get(j).tsym == of) {
                        all.add(t.tsym.type.getTypeArguments().get(j).tsym);
                    }
                }
            }
        }
        return all.stream();
    }

    /** The parameters of a record's own constructor are its fields. */
    private void components(MethodSymbol m) {
        for (VarSymbol p : m.params()) {
            Symbol field = m.owner.members().findFirst(p.name, s -> s instanceof VarSymbol);
            if (field != null) {
                flow(node(p), node(field), null);
                flow(node(field), compared, null);
            }
        }
    }

    /** A call that names the first method runs the second. */
    void runs(MethodSymbol named, MethodSymbol version) {
        if (named == version) {
            return;
        }
        for (int i = 0; i < version.params().size(); i++) {
            flow(node(named.params().get(i)), node(version.params().get(i)), null);
        }
        flow(result(version), node(named), null);
    }

    /** The library calls the method: what it hands over is of its own, or what it holds. */
    void outside(MethodSymbol library, MethodSymbol version) {
        for (int i = 0; i < version.params().size(); i++) {
            VarSymbol v = version.params().get(i);
            flow(held, node(v), v.type);
            give(library.params().get(i).type, node(v));
            give(v.type, node(v));
            if (library.name.contentEquals("equals")) {
                flow(compared, node(v), null);
            }
        }
        flow(result(version), held, null);
    }

    /** What is given to the interface's method gets to the parameters, and the results back. */
    void implement(Type type, List<VarSymbol> params, Node result) {
        MethodSymbol m = (MethodSymbol) JavaFrontend.types.findDescriptorSymbol(type.tsym);
        boolean own = reached.has(m.owner);
        for (int i = 0; i < params.size(); i++) {
            VarSymbol v = params.get(i);
            if (own) {
                flow(node(m.params().get(i)), node(v), null);
            } else {
                flow(held, node(v), v.type);
                give(v.type, node(v));
            }
        }
        flow(result, own ? node(m) : held, null);
    }

    /** The method that a reference names gets what is given to the interface's, in some of its parameters. */
    void reference(JCMemberReference tree) {
        MethodSymbol m = (MethodSymbol) JavaFrontend.types.findDescriptorSymbol(tree.type.tsym);
        boolean own = reached.has(m.owner);
        List<Node> from = own ? m.params().stream().map(this::node).toList() : List.of(held);
        MethodSymbol to = tree.sym instanceof MethodSymbol s ? (MethodSymbol) s.baseSymbol() : null;
        Node result = own ? node(m) : held;
        if (to == null) {
            any(result);
            return;
        }
        boolean here = reached.has(to.owner);
        for (Node f : from) {
            if (here) {
                to.params().forEach(v -> flow(f, node(v), v.type));
            } else {
                flow(f, held, null);
            }
        }
        if (here && !own) {
            to.params().forEach(v -> give(v.type, node(v)));
        }
        if (to.isConstructor()) {
            if (!tree.expr.type.hasTag(TypeTag.ARRAY)) {
                make((ClassSymbol) to.owner, result);
                if (here && ((ClassSymbol) to.owner).isRecord()) {
                    components(to);
                }
            }
        } else if (here) {
            flow(result(to), result, null);
        } else {
            flow(held, result, null);
            give(to.getReturnType(), result);
            // One that gives what it is asked of.
            from.forEach(f -> flow(f, result, null));
        }
    }

    /** The variables of a pattern get what is tested. */
    void pattern(JCTree pattern, Node tested) {
        switch (pattern) {
            case JCBindingPattern b -> flow(tested, node(b.var.sym), b.var.type);
            case JCRecordPattern r -> {
                int i = 0;
                for (RecordComponent c : ((ClassSymbol) r.type.tsym).getRecordComponents()) {
                    Symbol field = r.type.tsym.members().findFirst(c.name, s -> s instanceof VarSymbol);
                    pattern(r.nested.get(i++), reached.has(r.type.tsym) && field != null ? node(field) : unknown);
                }
            }
            case JCPatternCaseLabel p -> pattern(p.pat, tested);
            default -> { }
        }
    }

    /** Whether all that is of the type, in the whole program, is of these classes. */
    boolean only(String type, Set<String> classes) {
        return nodes.entrySet().stream().filter(e -> (e.getKey() instanceof VarSymbol v ? v.type
                : e.getKey() instanceof MethodSymbol m ? m.getReturnType() : JavaFrontend.symbols.objectType)
                .tsym.getQualifiedName().contentEquals(type)).allMatch(e -> !e.getValue().any
                && e.getValue().kinds.stream().allMatch(k -> classes.contains(k.of.getQualifiedName().toString())));
    }

    /** Whether no value of the expression can be of the class. */
    boolean never(JCExpression e, ClassSymbol c) {
        Node n = of(e);
        return n != null && !n.any && (buffer(c) && !buffers || n.kinds.stream().noneMatch(k -> can(k, c)));
    }

    /** Whether the class is one of the buffers that nothing gives unless it says so. */
    private static boolean buffer(ClassSymbol c) {
        return c.packge().getQualifiedName().contentEquals("java.nio");
    }

    /** Whether some variable, or what some method gives, is of the library's type. */
    boolean named(Symbol type) {
        return nodes.keySet().stream().anyMatch(of -> (of instanceof VarSymbol v ? v.type.tsym
                : of instanceof MethodSymbol m ? m.getReturnType().tsym : of instanceof JCExpression e ? e.type.tsym : null) == type);
    }
}
