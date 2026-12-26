import com.sun.tools.javac.code.TypeTag;
import com.sun.tools.javac.tree.JCTree;
import com.sun.tools.javac.tree.JCTree.*;
import com.sun.tools.javac.tree.TreeInfo;
import com.sun.tools.javac.tree.TreeMaker;
import com.sun.tools.javac.util.List;
import java.util.*;

/**
 * A {@code ListIterator} that a method keeps to itself is a position in the list: {@code it.next()} is
 * {@code list.get(i++)}, and {@code it.previous()} is {@code list.get(--i)}.
 */
final class ListPositions extends com.sun.tools.javac.tree.TreeTranslator {
    private static final Set<String> KNOWN = Set.of("hasNext", "next", "hasPrevious", "previous", "nextIndex", "previousIndex",
            "set", "add", "remove");

    static void rewrite(Collection<JCCompilationUnit> units) {
        units.forEach(unit -> new ListPositions().translate((JCTree) unit));
    }

    /** The methods around, the innermost first. */
    private final Deque<JCTree> around = new ArrayDeque<>();

    @Override
    public void visitMethodDef(JCMethodDecl m) {
        around.push(m);
        super.visitMethodDef(m);
        around.pop();
    }

    @Override
    public void visitBlock(JCBlock b) {
        super.visitBlock(b);
        b.stats = without(b.stats);
    }

    @Override
    public void visitCase(JCCase c) {
        super.visitCase(c);
        if (c.stats != null) {
            c.stats = without(c.stats);
        }
    }

    @Override
    public void visitForLoop(JCForLoop l) {
        super.visitForLoop(l);
        for (JCStatement s : l.init) {
            if (s instanceof JCVariableDecl v && Place.of(v, List.of(l), scope(l)) instanceof Place p) {
                List<JCStatement> kept = List.nil();
                for (JCStatement other : l.init) {
                    kept = other == v ? kept.appendList(p.start()) : kept.append(other);
                }
                l.init = kept;
                p.translate(l);
                result = p.items == null ? l : JavaFrontend.maker.at(l.pos).Block(0, List.of(p.items, l));
                return;
            }
        }
    }

    private JCTree scope(JCTree otherwise) {
        return around.isEmpty() ? otherwise : around.peek();
    }

    private List<JCStatement> without(List<JCStatement> stats) {
        List<JCStatement> out = List.nil();
        for (List<JCStatement> left = stats; left.nonEmpty(); left = left.tail) {
            if (left.head instanceof JCVariableDecl v && Place.of(v, left, scope(v)) instanceof Place p) {
                if (p.items != null) {
                    out = out.append(p.items);
                }
                out = out.appendList(p.start());
                left.tail.forEach(p::translate);
            } else {
                out = out.append(left.head);
            }
        }
        return out;
    }

    /** What stands for one iterator. */
    private static final class Place extends com.sun.tools.javac.tree.TreeTranslator {
        private final JCVariableDecl of;
        /** The list, under a name of its own if it has none that lasts. */
        private JCVariableDecl items;
        private String list;
        private String at;
        /** Where the last element was, if the iterator goes both ways and changes the list. */
        private String last;
        private JCExpression begin;
        private final Set<String> asked = new TreeSet<>();

        private Place(JCVariableDecl of) {
            this.of = of;
        }

        static Place of(JCVariableDecl v, List<? extends JCTree> scope, JCTree around) {
            if (v.vartype == null || !name(v.vartype).equals("ListIterator") || !(v.init != null
                    && TreeInfo.skipParens(v.init) instanceof JCMethodInvocation m && m.args.size() <= 1
                    && m.meth instanceof JCFieldAccess f && f.name.contentEquals("listIterator"))
                    || f.selected instanceof JCIdent x && x.name.contentEquals("super")) {
                return null;
            }
            Place p = new Place(v);
            for (JCTree s : scope) {
                if (!p.only(s)) {
                    return null;
                }
            }
            Set<String> names = new HashSet<>();
            Set<String> assigned = new HashSet<>();
            names(around, names, assigned);
            TreeMaker tree = JavaFrontend.maker.at(v.pos);
            if (f.selected instanceof JCIdent x && !assigned.contains(x.name.toString())) {
                p.list = x.name.toString();
            } else {
                p.list = free(names, "items", v.name + "Items");
                JCExpression type = Library.qualified(tree, "java.util.List", v.pos);
                if (v.vartype instanceof JCTypeApply a) {
                    type = tree.TypeApply(type, a.arguments);
                }
                p.items = tree.VarDef(tree.Modifiers(0), JavaFrontend.table.fromString(p.list), type, f.selected);
            }
            p.at = free(names, "i", "at", v.name + "At");
            boolean both = p.asked.contains("next") && p.asked.contains("previous");
            if (both && (p.asked.contains("set") || p.asked.contains("remove"))) {
                p.last = free(names, "last", v.name + "Last");
            }
            p.begin = m.args.isEmpty() ? tree.Literal(0) : m.args.head;
            return p;
        }

        private static String name(JCTree type) {
            String whole = (type instanceof JCTypeApply a ? a.clazz : type).toString();
            return whole.startsWith("java.util.") ? whole.substring("java.util.".length()) : whole;
        }

        private static String free(Set<String> names, String... wanted) {
            for (String w : wanted) {
                if (names.add(w)) {
                    return w;
                }
            }
            return wanted[wanted.length - 1];
        }

        private static void names(JCTree tree, Set<String> all, Set<String> assigned) {
            new com.sun.tools.javac.tree.TreeScanner() {
                @Override
                public void visitIdent(JCIdent i) {
                    all.add(i.name.toString());
                }

                @Override
                public void visitVarDef(JCVariableDecl v) {
                    all.add(v.name.toString());
                    super.visitVarDef(v);
                }

                @Override
                public void visitAssign(JCAssign a) {
                    assigned.add(a.lhs.toString());
                    super.visitAssign(a);
                }
            }.scan(tree);
        }

        /** The statements that make the position. */
        List<JCStatement> start() {
            TreeMaker tree = JavaFrontend.maker.at(of.pos);
            List<JCStatement> out = List.of(number(tree, at, begin));
            return last == null ? out : out.append(number(tree, last, tree.Unary(Tag.NEG, tree.Literal(1))));
        }

        private static JCStatement number(TreeMaker tree, String name, JCExpression value) {
            return tree.VarDef(tree.Modifiers(0), JavaFrontend.table.fromString(name), tree.TypeIdent(TypeTag.INT), value);
        }

        /** Whether the code only calls methods of the iterator, those that are known, right there. */
        private boolean only(JCTree s) {
            boolean[] only = {true};
            new com.sun.tools.javac.tree.TreeScanner() {
                private int inside;

                @Override
                public void visitApply(JCMethodInvocation m) {
                    if (m.meth instanceof JCFieldAccess f && f.selected instanceof JCIdent i && i.name.equals(of.name)) {
                        only[0] &= inside == 0 && KNOWN.contains(f.name.toString());
                        asked.add(f.name.toString());
                        scan(m.args);
                    } else {
                        super.visitApply(m);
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
                    only[0] &= !i.name.equals(of.name);
                }
            }.scan(s);
            return only[0];
        }

        @Override
        public void visitApply(JCMethodInvocation m) {
            super.visitApply(m);
            if (!(m.meth instanceof JCFieldAccess f && f.selected instanceof JCIdent x && x.name.equals(of.name))) {
                return;
            }
            TreeMaker tree = JavaFrontend.maker.at(m.pos);
            JCExpression i = named(tree, at);
            boolean forward = !asked.contains("previous");
            result = switch (f.name.toString()) {
                case "hasNext" -> tree.Parens(tree.Binary(Tag.LT, i, list(tree, "size", List.nil())));
                case "hasPrevious" -> tree.Parens(tree.Binary(Tag.GT, i, tree.Literal(0)));
                case "nextIndex" -> i;
                case "previousIndex" -> tree.Parens(tree.Binary(Tag.MINUS, i, tree.Literal(1)));
                case "next" -> list(tree, "get", List.of(noted(tree, tree.Unary(Tag.POSTINC, i))));
                case "previous" -> list(tree, "get", List.of(noted(tree, tree.Unary(Tag.PREDEC, i))));
                case "add" -> list(tree, "add", List.of(tree.Unary(Tag.POSTINC, i), m.args.head));
                case "set" -> list(tree, "set", List.of(last != null ? named(tree, last)
                        : forward ? tree.Binary(Tag.MINUS, i, tree.Literal(1)) : i, m.args.head));
                case "remove" -> list(tree, "remove", List.of(last != null
                        ? tree.Conditional(tree.Binary(Tag.GT, i, named(tree, last)), tree.Unary(Tag.PREDEC, i), named(tree, at))
                        : forward ? tree.Unary(Tag.PREDEC, i) : i));
                default -> throw new IllegalStateException(f.name.toString());
            };
        }

        /** {@code it.previous();} is a step, whatever is there. */
        @Override
        public void visitExec(JCExpressionStatement s) {
            boolean step = s.expr instanceof JCMethodInvocation m && m.args.isEmpty() && m.meth instanceof JCFieldAccess f
                    && f.selected instanceof JCIdent x && x.name.equals(of.name)
                    && (f.name.contentEquals("next") || f.name.contentEquals("previous"));
            super.visitExec(s);
            if (step && s.expr instanceof JCMethodInvocation get) {
                s.expr = get.args.head;
            }
        }

        private JCExpression noted(TreeMaker tree, JCExpression place) {
            return last == null ? place : tree.Assign(named(tree, last), place);
        }

        private JCExpression named(TreeMaker tree, String name) {
            return tree.Ident(JavaFrontend.table.fromString(name));
        }

        private JCExpression list(TreeMaker tree, String method, List<JCExpression> args) {
            return tree.Apply(List.nil(), tree.Select(named(tree, list), JavaFrontend.table.fromString(method)), args);
        }
    }
}
