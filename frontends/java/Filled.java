import com.sun.tools.javac.code.Flags;
import com.sun.tools.javac.tree.JCTree;
import com.sun.tools.javac.tree.JCTree.*;
import com.sun.tools.javac.util.ListBuffer;
import com.sun.tools.javac.util.Name;
import java.lang.reflect.Method;
import java.lang.reflect.Modifier;
import java.util.*;

/**
 * Containers that an anonymous subclass fills where it is made, {@code new HashMap<>() {{ put("a", 1); }}}:
 * the container is made first, and the calls are on it then. Nothing else is in such a class.
 */
final class Filled extends com.sun.tools.javac.tree.TreeTranslator {
    private static final Set<String> KINDS = Set.of("ArrayList", "LinkedList", "ArrayDeque", "Vector", "Stack", "PriorityQueue", "HashMap",
            "LinkedHashMap", "TreeMap", "HashSet", "LinkedHashSet", "TreeSet");

    private final Set<String> names = new HashSet<>();
    /** The type that the method or the function around gives, where it says so. */
    private JCExpression gives;

    private Filled(JCCompilationUnit unit) {
        new com.sun.tools.javac.tree.TreeScanner() {
            @Override
            public void visitIdent(JCIdent i) {
                names.add(i.name.toString());
            }

            @Override
            public void visitVarDef(JCVariableDecl v) {
                names.add(v.name.toString());
                super.visitVarDef(v);
            }

            @Override
            public void visitClassDef(JCClassDecl c) {
                names.add(c.name.toString());
                super.visitClassDef(c);
            }
        }.scan(unit);
    }

    static void rewrite(Collection<JCCompilationUnit> units) {
        Set<String> own = new HashSet<>();
        units.forEach(u -> new com.sun.tools.javac.tree.TreeScanner() {
            @Override
            public void visitClassDef(JCClassDecl c) {
                own.add(c.name.toString());
                super.visitClassDef(c);
            }
        }.scan(u));
        units.forEach(u -> {
            if (Collections.disjoint(own, KINDS)) {
                new Filled(u).translate((JCTree) u);
            }
        });
    }

    /** What fills a new container: the statements in the braces of its class. */
    private static List<JCStatement> fills(JCExpression e) {
        if (!(e instanceof JCNewClass n) || n.def == null || n.encl != null || kind(n) == null) {
            return null;
        }
        List<JCStatement> out = new ArrayList<>();
        for (JCTree def : n.def.defs) {
            if (def instanceof JCBlock b && (b.flags & Flags.STATIC) == 0) {
                out.addAll(b.stats);
            } else if (!(def instanceof JCVariableDecl v && v.name.contentEquals("serialVersionUID"))) {
                return null;
            }
        }
        return out;
    }

    private static Class<?> kind(JCNewClass n) {
        String name = (n.clazz instanceof JCTypeApply a ? a.clazz : n.clazz).toString();
        String plain = name.startsWith("java.util.") ? name.substring("java.util.".length()) : name;
        try {
            return KINDS.contains(plain) ? Class.forName("java.util." + plain) : null;
        } catch (ClassNotFoundException e) {
            return null;
        }
    }

    /** The container without what fills it, with the type that is wanted where it says none. */
    private static JCNewClass made(JCNewClass n) {
        n.def = null;
        return n;
    }

    /** The type of the container as the one that is declared says it, or null. */
    private static JCExpression typed(JCNewClass n, JCExpression declared) {
        if (n.clazz instanceof JCTypeApply a && !a.arguments.isEmpty()) {
            return new com.sun.tools.javac.tree.TreeCopier<Void>(JavaFrontend.maker).copy(a);
        }
        if (n.clazz instanceof JCTypeApply a && declared instanceof JCTypeApply d
                && d.arguments.size() == kind(n).getTypeParameters().length && d.arguments.stream().noneMatch(t -> t instanceof JCWildcard)) {
            var copier = new com.sun.tools.javac.tree.TreeCopier<Void>(JavaFrontend.maker);
            return JavaFrontend.maker.at(n.pos).TypeApply(copier.copy(a.clazz), copier.copy(d.arguments));
        }
        return null;
    }

    /** The statements, each call that is one of the container's on {@code to}. */
    private static List<JCStatement> on(List<JCStatement> all, Class<?> kind, Name to) {
        Set<String> calls = new HashSet<>();
        for (Method m : kind.getMethods()) {
            if (!Modifier.isStatic(m.getModifiers())) {
                calls.add(m.getName());
            }
        }
        var put = new com.sun.tools.javac.tree.TreeTranslator() {
            @Override
            public void visitApply(JCMethodInvocation m) {
                super.visitApply(m);
                if (m.meth instanceof JCIdent i && calls.contains(i.name.toString())) {
                    m.meth = JavaFrontend.maker.at(i.pos).Select(JavaFrontend.maker.at(i.pos).Ident(to), i.name);
                }
            }

            @Override
            public void visitIdent(JCIdent i) {
                result = i.name.contentEquals("this") ? JavaFrontend.maker.at(i.pos).Ident(to) : i;
            }

            @Override
            public void visitClassDef(JCClassDecl c) {
                result = c;
            }
        };
        return all.stream().map(put::translate).toList();
    }

    private Name fresh(Class<?> kind) {
        String word = Map.class.isAssignableFrom(kind) ? "map" : Set.class.isAssignableFrom(kind) ? "set" : "list";
        String name = word;
        for (int n = 2; !names.add(name); n++) {
            name = word + n;
        }
        return JavaFrontend.table.fromString(name);
    }

    /** {@code Type name = new Type(); name.add(..);} */
    private List<JCStatement> apart(JCNewClass n, List<JCStatement> fills, JCExpression type, Name name) {
        Class<?> kind = kind(n);
        var make = JavaFrontend.maker.at(n.pos);
        List<JCStatement> out = new ArrayList<>();
        out.add(make.VarDef(make.Modifiers(0), name, type, made(n)));
        out.addAll(on(fills, kind, name));
        return out;
    }

    private static com.sun.tools.javac.util.List<JCStatement> list(List<JCStatement> all) {
        return com.sun.tools.javac.util.List.from(all);
    }

    /** A variable that gets one is what the calls are on, as long as its type has them. */
    private List<JCStatement> filling(JCVariableDecl v, List<JCStatement> fills) {
        JCNewClass n = (JCNewClass) v.init;
        if (v.vartype == null || !declares(v.vartype, fills, kind(n))) {
            return null;
        }
        List<JCStatement> out = on(fills, kind(n), v.name);
        made(n);
        return out;
    }

    /** Whether the declared type has all that the statements call. */
    private static boolean declares(JCExpression type, List<JCStatement> fills, Class<?> kind) {
        String name = (type instanceof JCTypeApply a ? a.clazz : type).toString();
        String plain = name.startsWith("java.util.") ? name.substring("java.util.".length()) : name;
        Set<String> has = new HashSet<>();
        try {
            for (Method m : Class.forName("java.util." + plain).getMethods()) {
                has.add(m.getName());
            }
        } catch (ClassNotFoundException e) {
            return false;
        }
        boolean[] all = {true};
        Set<String> calls = new HashSet<>();
        for (Method m : kind.getMethods()) {
            calls.add(m.getName());
        }
        fills.forEach(s -> new com.sun.tools.javac.tree.TreeScanner() {
            @Override
            public void visitApply(JCMethodInvocation m) {
                all[0] &= !(m.meth instanceof JCIdent i) || !calls.contains(i.name.toString()) || has.contains(i.name.toString());
                super.visitApply(m);
            }
        }.scan(s));
        return all[0];
    }

    private static boolean declaring(List<JCStatement> all) {
        return all.stream().anyMatch(s -> s instanceof JCVariableDecl || s instanceof JCClassDecl);
    }

    @Override
    public void visitClassDef(JCClassDecl c) {
        JCExpression before = gives;
        gives = null;
        ListBuffer<JCTree> defs = new ListBuffer<>();
        for (JCTree def : c.defs) {
            List<JCStatement> fills = def instanceof JCVariableDecl v ? fills(v.init) : null;
            List<JCStatement> then = fills == null || (c.mods.flags & (Flags.INTERFACE | Flags.RECORD)) != 0 ? null
                    : filling((JCVariableDecl) def, fills);
            defs.append(translate(def));
            if (then != null) {
                long flags = ((JCVariableDecl) def).mods.flags & Flags.STATIC;
                defs.append(translate(JavaFrontend.maker.at(def.pos).Block(flags, list(then))));
            }
        }
        c.defs = defs.toList();
        result = c;
        gives = before;
    }

    @Override
    public void visitMethodDef(JCMethodDecl m) {
        JCExpression before = gives;
        gives = m.restype;
        super.visitMethodDef(m);
        gives = before;
    }

    @Override
    public void visitLambda(JCLambda l) {
        JCExpression before = gives;
        gives = null;
        super.visitLambda(l);
        gives = before;
    }

    @Override
    public void visitBlock(JCBlock b) {
        b.stats = apart(b.stats);
        result = b;
    }

    @Override
    public void visitCase(JCCase c) {
        // Each statement once: with cases in cases, twice would take twice as long for each of them.
        c.labels = translate(c.labels);
        c.guard = translate(c.guard);
        c.stats = apart(c.stats);
        result = c;
    }

    private com.sun.tools.javac.util.List<JCStatement> apart(com.sun.tools.javac.util.List<JCStatement> stats) {
        ListBuffer<JCStatement> out = new ListBuffer<>();
        for (JCStatement s : stats) {
            JCExpression made = s instanceof JCVariableDecl v ? v.init : s instanceof JCReturn r ? r.expr : null;
            List<JCStatement> fills = fills(made);
            List<JCStatement> then = null;
            if (fills != null && s instanceof JCVariableDecl v) {
                then = filling(v, fills);
                if (then != null) {
                    out.append(translate(s));
                    if (declaring(then)) {
                        then = List.of(JavaFrontend.maker.at(s.pos).Block(0, list(then)));
                    }
                }
            } else if (fills != null && s instanceof JCReturn r && typed((JCNewClass) made, gives) instanceof JCExpression type) {
                Name name = fresh(kind((JCNewClass) made));
                then = apart((JCNewClass) made, fills, type, name);
                r.expr = JavaFrontend.maker.at(r.pos).Ident(name);
                then.add(r);
            }
            if (then != null) {
                then.forEach(t -> out.append(translate(t)));
            } else {
                out.append(translate(s));
            }
        }
        return out.toList();
    }

    /** Elsewhere the statements are in an expression: the one case of a {@code switch}. */
    @Override
    public void visitNewClass(JCNewClass n) {
        List<JCStatement> fills = fills(n);
        JCExpression declared = fills == null ? null : typed(n, null);
        if (declared == null) {
            super.visitNewClass(n);
            return;
        }
        Name name = fresh(kind(n));
        List<JCStatement> all = apart(n, fills, declared, name);
        var make = JavaFrontend.maker.at(n.pos);
        all.add(make.Yield(make.Ident(name)));
        JCBlock body = make.Block(0, list(all));
        JCCase only = make.Case(com.sun.source.tree.CaseTree.CaseKind.RULE, com.sun.tools.javac.util.List.of(make.DefaultCaseLabel()), null,
                com.sun.tools.javac.util.List.of(body), body);
        result = translate(make.SwitchExpression(make.Parens(make.Literal(0)), com.sun.tools.javac.util.List.of(only)));
    }
}
