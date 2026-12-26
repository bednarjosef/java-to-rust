import com.sun.tools.javac.code.Flags;
import com.sun.tools.javac.code.Symbol;
import com.sun.tools.javac.code.Symbol.*;
import com.sun.tools.javac.code.Type;
import com.sun.tools.javac.tree.JCTree;
import com.sun.tools.javac.tree.JCTree.*;
import com.sun.tools.javac.tree.TreeInfo;
import com.sun.tools.javac.util.Name;
import java.util.*;
import java.util.function.Consumer;
import java.util.function.Function;
import java.util.regex.Pattern;

/**
 * Whether it can be seen when a class's static code runs. Java runs it at the class's first use;
 * Core gives the statics their first values when the program starts. That is the same as long as the
 * code prints and reads nothing, and neither changes nor reads what other code changes.
 */
final class StaticCode {
    /** A call: of what objects, or null for the one at work, and whether of that very method, as with super. */
    private record Call(MethodSymbol method, ClassSymbol on, boolean direct) {
    }

    /** Code, and of what class the object at work is that it runs for. */
    private record Work(JCTree code, ClassSymbol on) {
    }

    /** What a piece of code does itself, and what it calls. */
    private static final class Info {
        String seen;
        boolean fails;
        final Set<Call> calls = new LinkedHashSet<>();
        final Set<ClassSymbol> starts = new LinkedHashSet<>();
        final Set<ClassSymbol> creates = new LinkedHashSet<>();
        final Set<VarSymbol> reads = new LinkedHashSet<>();
        final Set<VarSymbol> writes = new LinkedHashSet<>();
        /** The fields of objects that get another value: those of others, and those of the object at work. */
        final Set<VarSymbol> sets = new HashSet<>();
        final Set<VarSymbol> setsOwn = new HashSet<>();
        boolean writesOwn;
    }

    /** The operations that change what they are called on, or an argument. */
    private static final Pattern CHANGES = Pattern.compile("(list\\.(push|insert|set|remove|sort|reverse$|swap|shuffle|replace)"
            + "|deque\\.(push|pop|offer|poll|remove)|set\\.(add|remove|poll)|map\\.(put|remove|compute|merge|poll|replace)"
            + "|clear|add_all|remove_|retain_all|sb\\.|array\\.(fill|sort|copy$)|rand\\.|iter\\.|entry\\.set).*");

    private final Lowering all;
    private final Map<JCTree, Info> infos = new IdentityHashMap<>();
    private final Map<ClassSymbol, String> known = new HashMap<>();
    /** The statics that code other than their own class's static code changes. */
    private Set<VarSymbol> changed;
    /** The classes whose code names a static, besides what gives it its first value. */
    private final Map<VarSymbol, Set<Symbol>> named = new HashMap<>();
    /** What the constructors do: the object at work is one that nobody else has yet. */
    private final Set<Info> making = Collections.newSetFromMap(new IdentityHashMap<>());

    /** The code that a call can run. */
    private final Map<Call, List<Work>> versions = new HashMap<>();

    StaticCode(Lowering all) {
        this.all = all;
    }

    private static List<JCTree> statics(JCClassDecl c) {
        List<JCTree> out = new ArrayList<>();
        for (JCTree def : c.defs) {
            if (def instanceof JCBlock b && b.isStatic() || def instanceof JCVariableDecl v && v.sym.isStatic() && v.init != null) {
                out.add(def);
            }
        }
        return out;
    }

    /** What of the class's static code can be seen from outside, in words, or null. */
    String seen(ClassSymbol c) {
        if (known.containsKey(c)) {
            return known.get(c);
        }
        known.put(c, null);
        String found = null;
        for (JCTree def : statics(all.classes.get(c))) {
            if (def instanceof JCBlock || (((JCVariableDecl) def).sym.flags() & Flags.ENUM) != 0 || all.reached.uses(((JCVariableDecl) def).sym)) {
                if (def instanceof JCBlock && info(def).fails) {
                    found = "throws";
                }
                found = found == null ? seen(c, def) : found;
            }
        }
        if (found == null && JavaFrontend.types.supertype(c.type).tsym instanceof ClassSymbol s && all.classes.containsKey(s)
                && seen(s) != null) {
            found = "extends " + s.name + ", whose static code " + seen(s);
        }
        known.put(c, found);
        return found;
    }

    /**
     * Whether the class's static code runs at the class's first use, in a method that every use
     * from outside calls first: it can be seen when it runs. Code that can throw is left out, as its
     * exception would become another, and so is an interface whose classes start it.
     */
    boolean late(ClassSymbol c) {
        return c != all.start && all.start != null && all.classes.containsKey(c) && all.reached.initialized.contains(c)
                && !c.isEnum() && c.type.allparams().isEmpty() && seen(c) != null && !(c.isInterface() && c.members().getSymbols(
                        m -> m instanceof MethodSymbol && (m.flags() & Flags.DEFAULT) != 0).iterator().hasNext())
                && statics(all.classes.get(c)).stream().allMatch(def -> search(def, i -> i.fails ? "throws" : null) == null);
    }

    /** The same for one initializer or static block of the class. */
    String seen(ClassSymbol c, JCTree code) {
        if (changed == null) {
            changed = new HashSet<>();
            Map<VarSymbol, ClassSymbol> begun = new HashMap<>();
            for (MethodSymbol m : all.reached.methods) {
                JCMethodDecl tree = all.reached.declaration(m);
                if (tree != null && tree.body != null) {
                    if (m.isConstructor() && m.owner instanceof ClassSymbol k && k.isEnum()) {
                        info(tree.body).writes.forEach(v -> begun.put(v, k));
                    } else {
                        changed.addAll(info(tree.body).writes);
                    }
                    names(m.owner, info(tree.body));
                }
            }
            for (ClassSymbol k : all.classes.keySet()) {
                for (JCTree def : all.classes.get(k).defs) {
                    if (def instanceof JCBlock || def instanceof JCVariableDecl v && v.init != null) {
                        names(k, info(def));
                    }
                    if (all.reached.created.contains(k) && (def instanceof JCBlock b && !b.isStatic()
                            || def instanceof JCVariableDecl v && v.init != null && !v.sym.isStatic())) {
                        changed.addAll(info(def).writes);
                    }
                }
            }
            // What the constants of an enum enter themselves in is as it stays when anybody looks at it.
            begun.forEach((v, k) -> {
                if (!alone(v, k)) {
                    changed.add(v);
                }
            });
        }
        return search(code, info -> {
            if (info.seen != null) {
                return info.seen;
            }
            for (VarSymbol v : info.writes) {
                if (v.owner != c && !alone(v, c)) {
                    return "changes " + v.owner.name + "." + v.name;
                }
            }
            for (VarSymbol v : info.reads) {
                if (v.owner != c && changed.contains(v) && !alone(v, c)) {
                    return "reads " + v.owner.name + "." + v.name + ", which changes";
                }
            }
            for (ClassSymbol k : info.starts) {
                if (k != c && all.classes.containsKey(k) && seen(k) != null) {
                    return "uses " + k.name + ", whose static code " + seen(k);
                }
            }
            return null;
        });
    }

    private void names(Symbol owner, Info info) {
        info.reads.forEach(v -> named.computeIfAbsent(v, k -> new HashSet<>()).add(owner));
        info.writes.forEach(v -> named.computeIfAbsent(v, k -> new HashSet<>()).add(owner));
    }

    /** Whether only code of the class itself, which its static code comes before, asks for a static of another one. */
    private boolean alone(VarSymbol v, ClassSymbol c) {
        return named.getOrDefault(v, Set.of()).equals(Set.of(c));
    }

    /** Whether the code, or what it calls, gives the variable another value, if it is one of an object that is there. */
    boolean sets(JCTree code, VarSymbol v) {
        if (making.isEmpty()) {
            for (MethodSymbol m : all.reached.methods) {
                if (m.isConstructor() && all.reached.declaration(m) instanceof JCMethodDecl tree && tree.body != null) {
                    making.add(info(tree.body));
                }
            }
        }
        return search(code, info -> info.sets.contains(v) || info.setsOwn.contains(v) && !making.contains(info) ? "" : null) != null;
    }

    /** What is found first in the code, or in code that it calls. */
    private String search(JCTree code, Function<Info, String> test) {
        Set<Object> done = new HashSet<>();
        Deque<Work> work = new ArrayDeque<>(List.of(new Work(code, null)));
        while (!work.isEmpty()) {
            Work now = work.pop();
            Info info = info(now.code);
            String found = test.apply(info);
            if (found != null) {
                return found;
            }
            for (ClassSymbol k : info.creates) {
                for (ClassSymbol at = k; at != null && all.classes.containsKey(at) && done.add("new " + at);
                        at = JavaFrontend.types.supertype(at.type).tsym instanceof ClassSymbol s ? s : null) {
                    for (JCTree def : all.classes.get(at).defs) {
                        if (def instanceof JCBlock b && !b.isStatic() || def instanceof JCVariableDecl v && !v.sym.isStatic() && v.init != null) {
                            work.add(new Work(def, k));
                        }
                    }
                }
            }
            // Whoever has a function that a static holds may call it.
            for (VarSymbol v : info.reads) {
                if (all.reached.declaration(v) instanceof JCVariableDecl d && function(d.init) && done.add(v)) {
                    work.add(new Work(TreeInfo.skipParens(d.init), null));
                }
            }
            for (Call c : info.calls) {
                ClassSymbol on = c.on != null ? c.on : now.on;
                // What is called by its name alone can be a method of the class around it.
                boolean other = on == null || !c.method.isConstructor() && !on.isSubClass(c.method.owner, JavaFrontend.types);
                Call call = new Call(c.method, other ? (ClassSymbol) c.method.owner : on, c.direct);
                if (done.add(call)) {
                    versions.computeIfAbsent(call, this::runs).stream().filter(done::add).forEach(work::add);
                }
            }
        }
        return null;
    }

    private List<Work> runs(Call call) {
        MethodSymbol m = call.method;
        Set<Work> found = new LinkedHashSet<>();
        Consumer<MethodSymbol> add = o -> {
            if (all.reached.declaration(o) instanceof JCMethodDecl own && own.body != null) {
                boolean above = call.on.isSubClass(o.owner, JavaFrontend.types);
                found.add(new Work(own.body, above ? call.on : (ClassSymbol) o.owner));
            }
        };
        if (call.direct || m.isStatic() || m.isConstructor()) {
            add.accept(m);
            return List.copyOf(found);
        }
        // One that a function is made of is of the type itself.
        if (Reachability.version(m, call.on) instanceof MethodSymbol o) {
            add.accept(o);
        }
        for (ClassSymbol k : all.reached.created) {
            if (k.isSubClass(call.on, JavaFrontend.types) && Reachability.version(m, k) instanceof MethodSymbol o) {
                add.accept(o);
            }
        }
        return List.copyOf(found);
    }

    /** Whether it makes no difference when the object is made: its constructor only keeps what it is given. */
    boolean keeps(JCNewClass n) {
        if (n.def != null || !all.classes.containsKey(n.type.tsym) || late((ClassSymbol) n.type.tsym)) {
            return false;
        }
        boolean[] other = new boolean[1];
        com.sun.tools.javac.tree.TreeScanner looks = new com.sun.tools.javac.tree.TreeScanner() {
            private void look(Symbol s) {
                other[0] |= s instanceof VarSymbol v && v.owner instanceof ClassSymbol c && (v.flags() & Flags.FINAL) == 0
                        && !n.type.tsym.isSubClass(c, JavaFrontend.types);
            }

            @Override
            public void visitIdent(JCIdent id) {
                look(id.sym);
            }

            @Override
            public void visitSelect(JCFieldAccess s) {
                super.visitSelect(s);
                look(s.sym);
            }
        };
        looks.scan(n.args);
        looks.scan(n.encl);
        String seen = search(n, i -> i.seen != null || i.fails || !i.writes.isEmpty() || !i.sets.isEmpty() || !i.reads.isEmpty() ? "seen" : null);
        if (seen != null || n.args.stream().anyMatch(a -> !ClassLowering.quiet(a))) {
            return false;
        }
        for (Call c : info(n).calls) {
            if (!c.method.isConstructor()) {
                return false;
            }
            looks.scan(all.reached.declaration(c.method).body);
        }
        return !other[0];
    }

    /** Whether the value is a function, nothing of which runs before somebody calls it. */
    static boolean function(JCExpression value) {
        JCExpression bare = value == null ? null : TreeInfo.skipParens(value);
        return bare instanceof JCLambda || bare instanceof JCMemberReference r && TreeInfo.symbol(r.expr) instanceof ClassSymbol;
    }

    /** The static field that a place is in: {@code TABLE} for {@code TABLE[i].size}. */
    private static VarSymbol root(JCTree place) {
        JCTree at = place instanceof JCExpression e ? TreeInfo.skipParens(e) : place;
        return switch (at) {
            case JCIdent id -> id.sym instanceof VarSymbol v && v.isStatic() ? v : null;
            case JCFieldAccess s -> s.sym instanceof VarSymbol v && v.isStatic() ? v : root(s.selected);
            case JCArrayAccess a -> root(a.indexed);
            case null, default -> null;
        };
    }

    /** Whether a value of the type is as it is for good: a constant of an enum, a text or a number. */
    private static boolean stays(Type type) {
        return JavaFrontend.types.unboxedTypeOrType(type).isPrimitive()
                || type.tsym instanceof ClassSymbol c && (c.isEnum() || c.getQualifiedName().contentEquals("java.lang.String"));
    }

    private Info info(JCTree code) {
        Info known = infos.get(code);
        if (known != null) {
            return known;
        }
        Info info = new Info();
        infos.put(code, info);
        new com.sun.tools.javac.tree.TreeScanner() {
            void write(JCTree place) {
                VarSymbol v = root(place);
                if (v != null && all.classes.containsKey(v.owner)) {
                    info.writes.add(v);
                } else if (!(place instanceof JCIdent id && id.sym.owner.kind != com.sun.tools.javac.code.Kinds.Kind.TYP)) {
                    info.writesOwn = true;
                }
            }

            void set(JCTree place) {
                if (TreeInfo.symbol(place) instanceof VarSymbol f && !f.isStatic()) {
                    boolean own = TreeInfo.skipParens(place) instanceof JCIdent || TreeInfo.skipParens(place) instanceof JCFieldAccess s
                            && s.selected instanceof JCIdent of && of.name.contentEquals("this");
                    (own ? info.setsOwn : info.sets).add(f);
                }
                write(place);
            }

            void name(Symbol s) {
                if (s instanceof VarSymbol v && v.isStatic() && v.getConstValue() == null) {
                    if (v.owner.getQualifiedName().contentEquals("java.lang.System")) {
                        info.seen = "uses System." + v.name;
                    } else if (all.classes.containsKey(v.owner)) {
                        info.reads.add(v);
                        info.starts.add((ClassSymbol) v.owner);
                    }
                }
            }

            @Override
            public void visitClassDef(JCClassDecl c) {
            }

            @Override
            public void visitVarDef(JCVariableDecl v) {
                if (!v.sym.isStatic() || !function(v.init)) {
                    super.visitVarDef(v);
                }
            }

            @Override
            public void visitIdent(JCIdent id) {
                name(id.sym);
            }

            @Override
            public void visitSelect(JCFieldAccess s) {
                super.visitSelect(s);
                name(s.sym);
            }

            @Override
            public void visitThrow(JCThrow t) {
                super.visitThrow(t);
                info.fails = true;
            }

            @Override
            public void visitAssign(JCAssign a) {
                super.visitAssign(a);
                set(a.lhs);
            }

            @Override
            public void visitAssignop(JCAssignOp a) {
                super.visitAssignop(a);
                set(a.lhs);
            }

            @Override
            public void visitUnary(JCUnary u) {
                super.visitUnary(u);
                if (u.getTag().isIncOrDecUnaryOp()) {
                    set(u.arg);
                }
            }

            void call(MethodSymbol m, JCTree on, List<? extends JCTree> args) {
                if (all.classes.containsKey(m.owner)) {
                    Name name = on == null ? null : TreeInfo.name(on);
                    boolean itself = on == null || on instanceof JCIdent && (name.contentEquals("this") || name.contentEquals("super"));
                    Type of = itself ? null : JavaFrontend.types.erasure(on.type);
                    boolean direct = on != null && name != null && name.contentEquals("super");
                    info.calls.add(new Call(m, of != null && of.tsym instanceof ClassSymbol c && c.isSubClass(m.owner, JavaFrontend.types)
                            ? c : itself ? null : (ClassSymbol) m.owner, direct));
                    if (m.isStatic() || m.isConstructor()) {
                        info.starts.add((ClassSymbol) m.owner);
                    }
                    JCMethodDecl tree = all.reached.declaration(m);
                    if (!m.isStatic() && on != null && root(on) != null && tree != null && tree.body != null && info(tree.body).writesOwn) {
                        write(on);
                    }
                    return;
                }
                String op = JavaOps.operation(m);
                if (op == null) {
                    return;
                }
                if (op.startsWith("input.") || op.equals("sys.exit")) {
                    info.seen = "calls " + m.owner.name + "." + m.name;
                }
                if (CHANGES.matcher(op).matches()) {
                    if (on != null) {
                        write(on);
                    }
                    args.forEach(a -> {
                        if (root(a) != null && !stays(a.type)) {
                            write(a);
                        }
                    });
                }
            }

            @Override
            public void visitApply(JCMethodInvocation t) {
                super.visitApply(t);
                if (TreeInfo.symbol(t.meth) instanceof MethodSymbol m) {
                    call((MethodSymbol) m.baseSymbol(), t.meth instanceof JCFieldAccess s ? s.selected : null, t.args);
                }
            }

            @Override
            public void visitReference(JCMemberReference r) {
                super.visitReference(r);
                if (r.sym instanceof MethodSymbol m) {
                    call((MethodSymbol) m.baseSymbol(), r.expr, List.of());
                }
            }

            @Override
            public void visitNewClass(JCNewClass n) {
                super.visitNewClass(n);
                ClassSymbol c = n.def != null ? n.def.sym : (ClassSymbol) n.type.tsym;
                info.starts.add(c);
                info.creates.add(c);
                if (n.constructor instanceof MethodSymbol m && all.classes.containsKey(m.owner)) {
                    info.calls.add(new Call((MethodSymbol) m.baseSymbol(), c, true));
                }
            }
        }.scan(code);
        return info;
    }
}
