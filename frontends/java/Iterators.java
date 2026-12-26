import com.sun.tools.javac.code.Flags;
import com.sun.tools.javac.tree.JCTree;
import com.sun.tools.javac.tree.JCTree.*;
import com.sun.tools.javac.tree.TreeInfo;
import java.util.*;

/**
 * The iterators of a program that has some of its own beside the library's, or hands them on. Core
 * knows the library's as places in what they go through, which no variable can hold beside an object
 * of the program.
 *
 * <p>An anonymous {@code Iterator} that only asks another one, so that nothing can be removed through
 * it, is that iterator. If the program has others still, or hands iterators on, a variable that is
 * only asked for the next element keeps the library's iterator, and one that goes elsewhere is a
 * {@code ListWalk}, a class in {@code library}.
 */
final class Iterators {
    private static final String WALK = Library.PREFIX + "java.util.ListWalk";

    static void rewrite(Collection<JCCompilationUnit> units) {
        units.forEach(unit -> new Asked().translate((JCTree) unit));
        boolean[] own = {false};
        boolean[] there = {false};
        for (JCCompilationUnit unit : units) {
            there[0] |= isWalk(unit);
            if (unit.getPackageName() == null || !unit.getPackageName().toString().startsWith(Library.PREFIX)) {
                new com.sun.tools.javac.tree.TreeScanner() {
                    @Override
                    public void visitClassDef(JCClassDecl c) {
                        own[0] |= c.implementing.stream().anyMatch(Iterators::isIterator);
                        super.visitClassDef(c);
                    }

                    @Override
                    public void visitMethodDef(JCMethodDecl m) {
                        // What `iterator` gives is mostly the one of a list that the object has.
                        own[0] |= m.restype != null && isIterator(m.restype) && !m.name.contentEquals("iterator")
                                || m.params.stream().anyMatch(p -> isIterator(p.vartype));
                        super.visitMethodDef(m);
                    }

                    @Override
                    public void visitNewClass(JCNewClass n) {
                        own[0] |= n.def != null && isIterator(n.clazz);
                        super.visitNewClass(n);
                    }
                }.scan(unit);
            }
        }
        for (JCCompilationUnit unit : units) {
            if (own[0] && there[0] && !isWalk(unit)) {
                new Walks().translate((JCTree) unit);
            }
        }
    }

    private static boolean isWalk(JCCompilationUnit unit) {
        return unit.getPackageName() != null && (unit.getPackageName() + ".ListWalk").equals(WALK)
                && unit.defs.stream().anyMatch(d -> d instanceof JCClassDecl c && c.name.contentEquals("ListWalk"));
    }

    private static boolean isIterator(JCExpression type) {
        String name = (type instanceof JCTypeApply a ? a.clazz : type).toString();
        return name.equals("Iterator") || name.equals("java.util.Iterator");
    }

    /** {@code x} in {@code x.name()}. */
    private static JCExpression calls(JCExpression e, String name) {
        return e != null && TreeInfo.skipParens(e) instanceof JCMethodInvocation m && m.args.isEmpty()
                && m.meth instanceof JCFieldAccess f && f.name.contentEquals(name) ? f.selected : null;
    }

    /** Gives {@code WALK.name(items)} for {@code items.iterator()}. */
    private static JCExpression walk(String name, JCExpression items) {
        var tree = JavaFrontend.maker.at(items.pos);
        JCExpression method = tree.Select(Library.qualified(tree, WALK, items.pos), JavaFrontend.table.fromString(name));
        return tree.Apply(com.sun.tools.javac.util.List.nil(), method, com.sun.tools.javac.util.List.of(items));
    }

    private static final class Walks extends com.sun.tools.javac.tree.TreeTranslator {
        /** The bodies around, the innermost first. */
        private final Deque<JCTree> around = new ArrayDeque<>();
        /** What gives something that is more than an {@code Iterator}. */
        private final Set<JCTree> exact = Collections.newSetFromMap(new IdentityHashMap<>());

        @Override
        public void visitMethodDef(JCMethodDecl m) {
            around.push(m);
            super.visitMethodDef(m);
            around.pop();
        }

        @Override
        public void visitVarDef(JCVariableDecl v) {
            JCExpression items = calls(v.init, "iterator");
            if (items != null && !(items instanceof JCIdent i && i.name.contentEquals("super"))
                    && (v.vartype == null || isIterator(v.vartype)) && !around.isEmpty() && (v.mods.flags & Flags.PARAMETER) == 0 && onlyAsked(around.peek(), v)) {
                items = translate(items);
                infer(v);
                v.init = walk("walk", items);
                result = v;
                return;
            }
            if (items != null && v.vartype != null && !isIterator(v.vartype)) {
                // One of a class of the program's own.
                exact.add(TreeInfo.skipParens(v.init));
            }
            super.visitVarDef(v);
        }

        @Override
        public void visitReturn(JCReturn r) {
            if (r.expr != null && around.peek() instanceof JCMethodDecl m && m.restype != null && !isIterator(m.restype)) {
                exact.add(TreeInfo.skipParens(r.expr));
            }
            super.visitReturn(r);
        }

        @Override
        public void visitLambda(JCLambda l) {
            around.push(l);
            super.visitLambda(l);
            around.pop();
        }

        @Override
        public void visitApply(JCMethodInvocation m) {
            JCExpression asked = calls(m, "next") != null ? calls(m, "next") : calls(m, "hasNext");
            if (calls(asked, "iterator") != null) {
                // `things.iterator().next()`: nothing is left of the iterator.
                exact.add(TreeInfo.skipParens(asked));
            }
            super.visitApply(m);
            if (m.meth instanceof JCFieldAccess f && f.name.contentEquals("forEachRemaining") && m.args.size() == 1
                    && calls(f.selected, "spliterator") == null) {
                m.meth = Library.qualified(JavaFrontend.maker.at(m.pos), WALK + ".rest", m.pos);
                m.args = m.args.prepend(f.selected);
                return;
            }
            JCExpression items = exact.contains(m) ? null : calls(m, "iterator");
            if (items != null && !(items instanceof JCIdent i && i.name.contentEquals("super")) && !endless(items)) {
                result = walk("of", items);
            } else if (m.args.isEmpty() && m.meth instanceof JCFieldAccess of && of.name.contentEquals("emptyIterator")
                    && of.selected.toString().endsWith("Collections")) {
                var tree = JavaFrontend.maker.at(m.pos);
                result = walk("of", tree.Apply(com.sun.tools.javac.util.List.nil(), Library.qualified(tree, "java.util.List.of", m.pos),
                        com.sun.tools.javac.util.List.nil()));
            }
        }
    }

    /** Whether the expression makes a stream that may have no end. */
    private static boolean endless(JCExpression e) {
        boolean[] found = {false};
        new com.sun.tools.javac.tree.TreeScanner() {
            @Override
            public void visitApply(JCMethodInvocation m) {
                String name = String.valueOf(TreeInfo.name(m.meth));
                found[0] |= name.equals("generate") || name.equals("iterate") && m.args.size() == 2;
                super.visitApply(m);
            }
        }.scan(e);
        return found[0];
    }

    /** Leaves the type of the variable to what it gets, as {@code var} does. */
    private static void infer(JCVariableDecl v) {
        v.vartype = null;
        try {
            // Newer versions of javac want to know where the type stood.
            JCVariableDecl.class.getField("typePos").setInt(v, v.pos);
        } catch (ReflectiveOperationException e) {
            // This one does not.
        }
    }

    /** Whether all that the body does with a variable of the name is to call its methods, right there. */
    private static boolean onlyAsked(JCTree body, JCVariableDecl v) {
        boolean[] only = {true};
        new com.sun.tools.javac.tree.TreeScanner() {
            private int inside;

            @Override
            public void visitSelect(JCFieldAccess s) {
                if (!(s.selected instanceof JCIdent) || inside > 0) {
                    super.visitSelect(s);
                }
            }

            @Override
            public void visitClassDef(JCClassDecl c) {
                inside++;
                super.visitClassDef(c);
                inside--;
            }

            @Override
            public void visitLambda(JCLambda l) {
                inside++;
                super.visitLambda(l);
                inside--;
            }

            @Override
            public void visitIdent(JCIdent i) {
                only[0] &= !i.name.equals(v.name);
            }

            @Override
            public void visitReference(JCMemberReference r) {
                scan(r.expr);
            }
        }.scan(body);
        return only[0];
    }

    /** Puts {@code items} for {@code new Iterator<T>() { public T next() { return items.next(); } .. }}. */
    private static final class Asked extends com.sun.tools.javac.tree.TreeTranslator {
        @Override
        public void visitNewClass(JCNewClass n) {
            super.visitNewClass(n);
            JCExpression other = n.def == null || !n.args.isEmpty() || !isIterator(n.clazz) ? null : asked(n);
            if (other != null) {
                result = other;
            }
        }

        /** {@code things.spliterator().forEachRemaining(use)} is a loop over the things. */
        @Override
        public void visitApply(JCMethodInvocation m) {
            super.visitApply(m);
            JCExpression things = m.meth instanceof JCFieldAccess f && f.name.contentEquals("forEachRemaining") ? calls(f.selected, "spliterator") : null;
            if (things != null) {
                m.meth = JavaFrontend.maker.at(m.meth.pos).Select(things, JavaFrontend.table.fromString("forEach"));
            }
        }

        /** The iterator that all of the class's methods hand their calls on to, or null. */
        private static JCExpression asked(JCNewClass n) {
            JCVariableDecl field = null;
            Map<String, JCExpression> asks = new HashMap<>();
            for (JCTree def : n.def.defs) {
                if (def instanceof JCVariableDecl v && field == null && v.init != null) {
                    field = v;
                } else if (def instanceof JCMethodDecl m && m.params.isEmpty() && m.body.stats.size() == 1) {
                    JCStatement only = m.body.stats.head;
                    JCExpression e = only instanceof JCReturn r ? r.expr : only instanceof JCExpressionStatement s ? s.expr : null;
                    String name = m.name.toString();
                    if (!name.equals("remove") || !(only instanceof JCThrow) && calls(e, name) == null) {
                        asks.put(name, calls(e, name) instanceof JCIdent x ? x : null);
                    }
                } else {
                    return null;
                }
            }
            JCExpression next = asks.get("next");
            JCExpression there = asks.get("hasNext");
            if (asks.size() != 2 || next == null || there == null || !next.toString().equals(there.toString())) {
                return null;
            }
            return field == null ? next : field.name.contentEquals(next.toString()) ? field.init : null;
        }
    }
}
