import com.sun.tools.javac.code.Symbol.*;
import com.sun.tools.javac.code.*;
import com.sun.tools.javac.tree.JCTree;
import com.sun.tools.javac.tree.JCTree.*;
import com.sun.tools.javac.tree.TreeInfo;
import java.util.*;

/**
 * Builders where a {@code CharSequence} is wanted: a variable of that type is a text, so it gets the
 * builder's text, if nothing changes the builder afterwards. What gives a builder back or keeps it
 * has often just made it. A method that only looks at its parameter can have the text of any builder.
 */
final class Sequences extends com.sun.tools.javac.tree.TreeTranslator {
    /** What a builder is asked without being changed. */
    private static final Set<String> ASKS = Set.of("length", "charAt", "isEmpty", "toString", "indexOf", "lastIndexOf", "substring",
            "subSequence", "compareTo", "chars", "codePointAt", "equals", "hashCode");

    /** The program's methods, by their names. */
    private final Map<String, List<JCMethodDecl>> methods;
    private JCMethodDecl method;
    /** Whether what is around is run later than the method. */
    private boolean later;

    private Sequences(Map<String, List<JCMethodDecl>> methods) {
        this.methods = methods;
    }

    static void rewrite(Collection<JCCompilationUnit> units) {
        Map<String, List<JCMethodDecl>> methods = new HashMap<>();
        boolean[] told = {false};
        units.forEach(unit -> new com.sun.tools.javac.tree.TreeScanner() {
            @Override
            public void visitMethodDef(JCMethodDecl m) {
                super.visitMethodDef(m);
                methods.computeIfAbsent(m.name.toString(), k -> new ArrayList<>()).add(m);
            }

            @Override
            public void visitTypeTest(JCInstanceOf i) {
                super.visitTypeTest(i);
                told[0] |= is(i.expr.type, "CharSequence");
            }

            @Override
            public void visitTypeCast(JCTypeCast c) {
                super.visitTypeCast(c);
                told[0] |= is(c.expr.type, "CharSequence") && builder(c.type);
            }
        }.scan(unit));
        // A program that asks what a text is can tell a builder from its text.
        if (!told[0]) {
            units.forEach(unit -> new Sequences(methods).translate((JCTree) unit));
        }
    }

    private static boolean is(Type type, String... names) {
        return type != null && type.tsym != null && Arrays.stream(names).anyMatch(n -> type.tsym.getQualifiedName().contentEquals("java.lang." + n));
    }

    private static boolean builder(Type type) {
        return is(type, "StringBuilder", "StringBuffer");
    }

    @Override
    public void visitMethodDef(JCMethodDecl m) {
        JCMethodDecl around = method;
        boolean before = later;
        method = m;
        later = false;
        super.visitMethodDef(m);
        method = around;
        later = before;
    }

    @Override
    public void visitLambda(JCLambda l) {
        boolean before = later;
        later = true;
        super.visitLambda(l);
        later = before;
    }

    @Override
    public void visitReturn(JCReturn r) {
        super.visitReturn(r);
        if (r.expr != null && !later && method != null && method.sym != null) {
            r.expr = text(r.expr, method.sym.type.getReturnType(), true);
        }
    }

    @Override
    public void visitVarDef(JCVariableDecl v) {
        super.visitVarDef(v);
        if (v.init != null && v.sym != null) {
            v.init = text(v.init, v.sym.type, false);
        }
    }

    @Override
    public void visitAssign(JCAssign a) {
        super.visitAssign(a);
        a.rhs = text(a.rhs, a.lhs.type, false);
    }

    @Override
    public void visitNewArray(JCNewArray a) {
        super.visitNewArray(a);
        if (a.elems != null && a.type instanceof Type.ArrayType t) {
            a.elems = a.elems.map(e -> text(e, t.elemtype, false));
        }
    }

    @Override
    public void visitApply(JCMethodInvocation m) {
        super.visitApply(m);
        if (TreeInfo.symbol(m.meth) instanceof MethodSymbol called) {
            m.args = arguments(called, m.args, m.varargsElement);
        }
    }

    @Override
    public void visitNewClass(JCNewClass n) {
        super.visitNewClass(n);
        if (n.constructor instanceof MethodSymbol called) {
            n.args = arguments(called, n.args, n.varargsElement);
        }
    }

    private com.sun.tools.javac.util.List<JCExpression> arguments(MethodSymbol called, com.sun.tools.javac.util.List<JCExpression> args,
            Type rest) {
        List<JCMethodDecl> ours = methods.getOrDefault(called.name.toString(), List.of()).stream()
                .filter(m -> m.params.size() == called.params().size()).toList();
        if (ours.isEmpty()) {
            return args;
        }
        var given = new com.sun.tools.javac.util.ListBuffer<JCExpression>();
        for (JCExpression arg : args) {
            int i = Math.min(given.size(), called.params().size() - 1);
            Type to = rest != null && i == called.params().size() - 1 ? rest : called.params().get(i).type;
            boolean alone = root(arg) instanceof JCIdent id && args.stream().filter(a -> root(a) instanceof JCIdent o && o.sym == id.sym).count() == 1;
            given.add(rest == null && alone && builder(arg.type) && is(to, "CharSequence") && ours.stream().allMatch(m -> onlyLooks(m, i))
                    ? textOf(arg) : text(arg, to, false));
        }
        return given.toList();
    }

    /** Whether the method keeps nothing of the text that it gets. */
    private static boolean onlyLooks(JCMethodDecl m, int parameter) {
        if (m.body == null) {
            return false;
        }
        Changes uses = new Changes(m.params.get(parameter).sym, null);
        uses.scan(m.body);
        return !uses.changed;
    }

    /** The expression, or the text of the builder that it gives. */
    private JCExpression text(JCExpression e, Type to, boolean leaves) {
        if (!is(to, "CharSequence")) {
            return e;
        }
        if (TreeInfo.skipParens(e) instanceof JCConditional c) {
            c.truepart = text(c.truepart, to, leaves);
            c.falsepart = text(c.falsepart, to, leaves);
            return e;
        }
        return builder(e.type) && finished(e, leaves) ? textOf(e) : e;
    }

    private static JCExpression textOf(JCExpression e) {
        var maker = JavaFrontend.maker.at(e.pos);
        var made = JavaFrontend.symbols.stringType.tsym;
        for (Symbol s : e.type.tsym.members().getSymbolsByName(made.name.table.fromString("toString"))) {
            JCExpression called = maker.Select(e, s);
            called.type = s.type;
            JCMethodInvocation call = maker.Apply(com.sun.tools.javac.util.List.nil(), called, com.sun.tools.javac.util.List.nil());
            call.type = JavaFrontend.symbols.stringType;
            return call;
        }
        return e;
    }

    /** What a chain of changes is made to. */
    private static JCExpression root(JCExpression e) {
        JCExpression bare = TreeInfo.skipParens(e);
        return bare instanceof JCMethodInvocation m && TreeInfo.skipParens(m.meth) instanceof JCFieldAccess f && builder(f.selected.type)
                && builder(m.type) ? root(f.selected) : bare;
    }

    /** Whether nothing changes the builder that the expression gives after it was given. */
    private boolean finished(JCExpression e, boolean leaves) {
        JCExpression root = root(e);
        if (root instanceof JCNewClass) {
            return true;
        }
        if (later || method == null || !(root instanceof JCIdent id) || !(id.sym instanceof VarSymbol v)
                || v.owner != method.sym || method.params.stream().anyMatch(p -> p.sym == v)) {
            return false;
        }
        Changes changes = new Changes(v, e);
        changes.scan(method.body);
        return !changes.hidden && !changes.after && (leaves || !changes.around);
    }

    /** Where a builder that a variable holds is changed, or goes where it can be. */
    private static final class Changes extends com.sun.tools.javac.tree.TreeScanner {
        private final VarSymbol builder;
        private final JCExpression given;
        private boolean passed;
        /** Whether that is in code that runs at another time, after the place, or in a loop around it. */
        private boolean hidden;
        private boolean after;
        private boolean around;
        private int nested;
        private boolean changed;

        Changes(VarSymbol builder, JCExpression given) {
            this.builder = builder;
            this.given = given;
        }

        @Override
        public void scan(JCTree tree) {
            boolean loop = tree instanceof JCForLoop || tree instanceof JCEnhancedForLoop || tree instanceof JCWhileLoop || tree instanceof JCDoWhileLoop;
            boolean elsewhere = tree instanceof JCLambda || tree instanceof JCClassDecl;
            nested += elsewhere ? 1 : 0;
            boolean before = passed;
            boolean changedBefore = changed;
            changed &= !loop;
            super.scan(tree);
            if (loop) {
                around |= changed && passed && !before && !declares(tree);
                changed |= changedBefore;
            }
            passed |= tree == given;
            nested -= elsewhere ? 1 : 0;
        }

        /** Whether each turn of the loop has a builder of its own. */
        private boolean declares(JCTree loop) {
            boolean[] found = {false};
            new com.sun.tools.javac.tree.TreeScanner() {
                @Override
                public void visitVarDef(JCVariableDecl v) {
                    found[0] |= v.sym == builder;
                    super.visitVarDef(v);
                }
            }.scan(loop);
            return found[0];
        }

        @Override
        public void visitApply(JCMethodInvocation m) {
            if (TreeInfo.skipParens(m.meth) instanceof JCFieldAccess f) {
                if (!ASKS.contains(f.name.toString())) {
                    scan(f.selected);
                } else {
                    asked(f.selected);
                }
                boolean writes = is(f.selected.type, "String", "StringBuilder", "StringBuffer")
                        || f.selected.type != null && f.selected.type.tsym.getQualifiedName().contentEquals("java.io.PrintStream");
                m.args.forEach(writes ? this::asked : this::scan);
            } else {
                super.visitApply(m);
            }
        }

        @Override
        public void visitBinary(JCBinary b) {
            // A sum has the text of what it adds.
            asked(b.lhs);
            asked(b.rhs);
        }

        /** An expression that is only looked at. */
        private void asked(JCExpression e) {
            if (!(TreeInfo.skipParens(e) instanceof JCIdent id && id.sym == builder)) {
                scan(e);
            }
        }

        @Override
        public void visitIdent(JCIdent id) {
            if (id.sym == builder) {
                changed = true;
                hidden |= nested > 0;
                after |= passed;
            }
        }
    }
}
