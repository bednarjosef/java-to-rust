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
 * What of the program can run, starting at {@code main}. A call of a method reaches the versions of
 * it that the classes with a {@code new} somewhere in reached code have; a method that overrides one
 * of the library's is reached with its class, since the library may call it. The rest is left out of
 * Core, whatever it uses.
 */
final class Reachability extends com.sun.tools.javac.tree.TreeScanner {
    private final Map<ClassSymbol, JCClassDecl> classes;
    private final Map<MethodSymbol, JCMethodDecl> declarations = new HashMap<>();
    private final Map<VarSymbol, JCVariableDecl> variables = new HashMap<>();
    /** Methods and constructors that can run. */
    final Set<MethodSymbol> methods = new HashSet<>();
    /** Methods that a call names, whichever version of them it runs. */
    final Set<MethodSymbol> called = new LinkedHashSet<>();
    /** Classes that objects are made of. */
    final Set<ClassSymbol> created = new LinkedHashSet<>();
    /** Classes whose static code runs. */
    final Set<ClassSymbol> initialized = new HashSet<>();
    final Set<VarSymbol> fields = new HashSet<>();
    /** Classes that objects are made of or that such a class extends. */
    final Set<ClassSymbol> constructed = new HashSet<>();
    /** Whether something is done with a {@code java.util.Stack}. */
    boolean stacks;
    private boolean sets;
    /** What the lists hold that are made as a {@code CopyOnWriteArrayList}, or a set like it. */
    private final Set<Symbol> kept = new HashSet<>();
    private final Deque<JCTree> work = new ArrayDeque<>();
    /** Of which classes the program's values are. */
    private final Kinds kinds = new Kinds(this);
    /** What the values go to that `return` gives, in the code that is being scanned. */
    private Kinds.Node returns;
    /** The tests for a class in reached code, and what runs only if one of them holds. */
    private final Set<JCInstanceOf> tests = new LinkedHashSet<>();
    private final Map<JCTree, Waiting> waiting = new LinkedHashMap<>();

    /** Code that runs only if the test holds, and what the values go to that it returns. */
    private record Waiting(JCInstanceOf test, Kinds.Node returns) {}
    /** Everything counts as reached: a survey of code that has no main method. */
    private boolean everything;

    /** Members that javac refuses. */
    private final Set<JCTree> broken;

    Reachability(Map<ClassSymbol, JCClassDecl> classes, Set<JCTree> broken) {
        this.classes = classes;
        this.broken = broken;
        for (JCClassDecl c : classes.values()) {
            for (JCTree def : c.defs) {
                if (def instanceof JCMethodDecl m) {
                    declarations.put(m.sym, m);
                } else if (def instanceof JCVariableDecl v) {
                    variables.put(v.sym, v);
                }
            }
        }
    }

    void from(MethodSymbol main) {
        initialize((ClassSymbol) main.owner);
        reach(main);
        run();
    }

    void everything() {
        everything = true;
        for (ClassSymbol c : classes.keySet()) {
            if ((c.flags() & Flags.ANNOTATION) == 0) {
                created.add(c);
                initialized.add(c);
                constructed.add(c);
            }
        }
    }

    JCVariableDecl declaration(VarSymbol v) {
        return variables.get(v);
    }

    JCMethodDecl declaration(MethodSymbol m) {
        return declarations.get(m);
    }

    boolean runs(MethodSymbol m) {
        return everything || methods.contains(m);
    }

    /** Whether the program can come to a member of a class, or to a class itself. */
    boolean comesTo(JCTree member) {
        return switch (member) {
            case JCMethodDecl m -> m.sym == null || methods.contains(m.sym);
            case JCVariableDecl v -> v.sym == null || uses(v.sym);
            case JCClassDecl c -> c.sym == null || initialized.contains(c.sym) || constructed.contains(c.sym);
            // An import or an annotation: whether a method is one that a class here has not, for one.
            default -> false;
        };
    }

    /** Whether a {@code Class<T>} of the program can be a class below {@code T}. */
    boolean loose() {
        return kinds.loose;
    }

    /** Whether the program sets properties of the JVM. */
    boolean sets() {
        return sets || everything;
    }

    /** Whether everything that is written to as an {@code Appendable} is a text in the making. */
    boolean builds() {
        return !everything && kinds.only("java.lang.Appendable", Set.of("java.lang.StringBuilder", "java.lang.StringBuffer"));
    }

    /** Whether some call can mean the method: it names it, or one that it overrides or that overrides it. */
    boolean named(MethodSymbol m) {
        return everything || called.stream().anyMatch(o -> o == m || o.name == m.name
                && (m.overrides(o, (ClassSymbol) m.owner, JavaFrontend.types, false)
                || o.overrides(m, (ClassSymbol) o.owner, JavaFrontend.types, false)));
    }

    /** Whether the program needs the field: something names it, or making the object gives it a value. */
    boolean uses(VarSymbol v) {
        return everything || fields.contains(v) || v.owner instanceof ClassSymbol c && !v.isStatic()
                && (c.isRecord() || constructed.contains(c) && variables.get(v) != null && variables.get(v).init != null);
    }

    /** Whether a container of the type, with such elements, can be one that copies itself when it is changed. */
    boolean snapshots(Type container, Type element) {
        String name = container.tsym.getQualifiedName().toString();
        return keeps(name) || container.tsym.isInterface() && kept.contains(JavaFrontend.types.erasure(element).tsym);
    }

    private static boolean keeps(String name) {
        return name.startsWith("java.util.concurrent.CopyOnWrite");
    }

    private void run() {
        while (!work.isEmpty()) {
            scan(work.pop());
            if (work.isEmpty()) {
                Map<JCTree, Waiting> ready = new LinkedHashMap<>(waiting);
                ready.values().removeIf(w -> never(w.test));
                waiting.keySet().removeAll(ready.keySet());
                ready.forEach((part, w) -> {
                    returns = w.returns;
                    scan(part);
                });
                returns = null;
            }
        }
    }

    /** Whether the class is one of the program's. */
    boolean has(Symbol c) {
        return classes.containsKey(c);
    }

    /** Whether no value that gets to the test is of the class that it is for. */
    private boolean never(JCInstanceOf test) {
        Type type = test.pattern instanceof JCPattern p ? p.type : ((JCTree) test.pattern).type;
        return !everything && type.tsym instanceof ClassSymbol c && type.hasTag(TypeTag.CLASS) && !Lowering.isException(type)
                && !c.packge().getQualifiedName().contentEquals("java.lang") && plain(test.expr) && kinds.never(test.expr, c);
    }

    /** Whether nothing happens where the expression is evaluated. */
    private boolean plain(JCExpression e) {
        return switch (TreeInfo.skipParens(e)) {
            case JCIdent i -> true;
            case JCFieldAccess f -> f.sym instanceof VarSymbol && f.selected instanceof JCIdent i && i.name.contentEquals("this");
            // A method that only gives a field.
            case JCMethodInvocation m when TreeInfo.symbol(m.meth) instanceof MethodSymbol s && declarations.get(s) != null -> {
                JCBlock body = declarations.get(s).body;
                yield m.args.isEmpty() && (!(m.meth instanceof JCFieldAccess f) || plain(f.selected)) && body != null
                        && body.stats.size() == 1 && body.stats.head instanceof JCReturn r && r.expr != null && plain(r.expr)
                        && methods.stream().noneMatch(o -> o != s && o.name == s.name && o.overrides(s, (ClassSymbol) o.owner, JavaFrontend.types, false));
            }
            default -> false;
        };
    }

    /** The test that no value passes, where the condition is only {@code truth} if one does. */
    private JCInstanceOf waits(JCExpression condition, boolean truth) {
        return switch (TreeInfo.skipParens(condition)) {
            case JCInstanceOf i when truth && never(i) -> i;
            case JCUnary u when u.hasTag(JCTree.Tag.NOT) -> waits(u.arg, !truth);
            case JCBinary b when b.hasTag(truth ? JCTree.Tag.AND : JCTree.Tag.OR) -> {
                JCInstanceOf left = waits(b.lhs, truth);
                yield left != null ? left : waits(b.rhs, truth);
            }
            default -> null;
        };
    }

    /** Reaches a part of the program that only runs if the condition is {@code truth}. */
    private void scan(JCTree part, JCExpression condition, boolean truth) {
        JCInstanceOf test = part == null ? null : waits(condition, truth);
        if (test == null) {
            scan(part);
        } else {
            waiting.put(part, new Waiting(test, returns));
        }
    }

    @Override
    public void visitTypeTest(JCInstanceOf tree) {
        super.visitTypeTest(tree);
        kinds.pattern(tree.pattern, kinds.of(tree.expr));
        tests.add(tree);
    }

    @Override
    public void visitIf(JCIf tree) {
        scan(tree.cond);
        scan(tree.thenpart, tree.cond, true);
        scan(tree.elsepart, tree.cond, false);
    }

    @Override
    public void visitConditional(JCConditional tree) {
        scan(tree.cond);
        scan(tree.truepart, tree.cond, true);
        scan(tree.falsepart, tree.cond, false);
    }

    @Override
    public void visitBinary(JCBinary tree) {
        scan(tree.lhs);
        if (tree.hasTag(JCTree.Tag.AND) || tree.hasTag(JCTree.Tag.OR)) {
            scan(tree.rhs, tree.lhs, tree.hasTag(JCTree.Tag.AND));
        } else {
            scan(tree.rhs);
        }
    }

    /** Takes the tests that no value passes out of the program, with what only runs if one does. */
    void settle() {
        Set<JCInstanceOf> failing = new HashSet<>();
        tests.stream().filter(this::never).forEach(failing::add);
        if (failing.isEmpty()) {
            return;
        }
        var tree = JavaFrontend.maker;
        var settled = new com.sun.tools.javac.tree.TreeTranslator() {
            JCExpression literal(JCTree at, boolean truth) {
                JCLiteral l = tree.at(at.pos).Literal(truth);
                l.type = JavaFrontend.symbols.booleanType.constType(truth ? 1 : 0);
                return l;
            }

            Boolean truth(JCExpression e) {
                return TreeInfo.skipParens(e) instanceof JCLiteral l && l.typetag == TypeTag.BOOLEAN ? (Boolean) l.getValue() : null;
            }

            @Override
            public void visitTypeTest(JCInstanceOf i) {
                super.visitTypeTest(i);
                if (failing.contains(i)) {
                    result = literal(i, false);
                }
            }

            @Override
            public void visitUnary(JCUnary u) {
                super.visitUnary(u);
                if (u.hasTag(JCTree.Tag.NOT) && truth(u.arg) != null) {
                    result = literal(u, !truth(u.arg));
                }
            }

            @Override
            public void visitBinary(JCBinary b) {
                super.visitBinary(b);
                if (b.hasTag(JCTree.Tag.AND) || b.hasTag(JCTree.Tag.OR)) {
                    boolean and = b.hasTag(JCTree.Tag.AND);
                    if (truth(b.lhs) != null) {
                        result = truth(b.lhs) == and ? b.rhs : b.lhs;
                    } else if (truth(b.rhs) != null && truth(b.rhs) == and) {
                        result = b.lhs;
                    }
                }
            }

            @Override
            public void visitIf(JCIf i) {
                super.visitIf(i);
                if (truth(i.cond) != null) {
                    JCStatement left = truth(i.cond) ? i.thenpart : i.elsepart;
                    result = left == null ? tree.at(i.pos).Skip() : left;
                }
            }

            @Override
            public void visitConditional(JCConditional c) {
                super.visitConditional(c);
                if (truth(c.cond) != null) {
                    result = truth(c.cond) ? c.truepart : c.falsepart;
                }
            }
        };
        classes.values().forEach(c -> settled.translate((JCTree) c));
    }

    @Override
    public void visitMethodDef(JCMethodDecl tree) {
        Kinds.Node around = returns;
        returns = kinds.result(tree.sym);
        scan(tree.body);
        returns = around;
    }

    @Override
    public void visitLambda(JCLambda tree) {
        Kinds.Node around = returns;
        returns = kinds.node(tree.params);
        kinds.implement(tree.type, tree.params.stream().map(v -> v.sym).toList(), returns);
        if (tree.body instanceof JCExpression e) {
            kinds.flow(e, returns);
        }
        super.visitLambda(tree);
        returns = around;
    }

    @Override
    public void visitReturn(JCReturn tree) {
        kinds.flow(tree.expr, returns);
        super.visitReturn(tree);
    }

    @Override
    public void visitYield(JCYield tree) {
        kinds.flow(tree.value, kinds.node(tree.target));
        super.visitYield(tree);
    }

    @Override
    public void visitVarDef(JCVariableDecl tree) {
        kinds.flow(tree.init, kinds.node(tree.sym));
        super.visitVarDef(tree);
    }

    @Override
    public void visitAssign(JCAssign tree) {
        Symbol to = TreeInfo.symbol(tree.lhs);
        kinds.flow(tree.rhs, to instanceof VarSymbol v ? kinds.node(v.baseSymbol()) : kinds.held);
        super.visitAssign(tree);
    }

    @Override
    public void visitNewArray(JCNewArray tree) {
        if (tree.elems != null) {
            tree.elems.forEach(e -> kinds.flow(e, kinds.held));
        }
        super.visitNewArray(tree);
    }

    @Override
    public void visitForeachLoop(JCEnhancedForLoop tree) {
        kinds.flow(kinds.held, kinds.node(tree.var.sym), tree.var.type);
        kinds.give(tree.var.type, kinds.node(tree.var.sym));
        super.visitForeachLoop(tree);
    }

    @Override
    public void visitSwitch(JCSwitch tree) {
        cases(tree.selector, tree.cases);
        super.visitSwitch(tree);
    }

    @Override
    public void visitSwitchExpression(JCSwitchExpression tree) {
        cases(tree.selector, tree.cases);
        super.visitSwitchExpression(tree);
    }

    private void cases(JCExpression selector, List<JCCase> cases) {
        cases.forEach(c -> c.labels.forEach(l -> kinds.pattern(l, kinds.of(selector))));
    }

    private void reach(MethodSymbol m) {
        if (!methods.add(m) || !declarations.containsKey(m)) {
            return;
        }
        JCMethodDecl tree = declarations.get(m);
        if (tree.body != null && !broken.contains(tree)) {
            work.add(tree);
            if (m.isConstructor() && tree.body.stats.stream().noneMatch(Reachability::constructs)
                    && JavaFrontend.types.supertype(m.owner.type).tsym instanceof ClassSymbol s) {
                for (Symbol c : s.members().getSymbolsByName(m.name)) {
                    if (c instanceof MethodSymbol k && k.params().isEmpty()) {
                        reach(k);
                    }
                }
            }
        }
    }

    /** {@code this(...)} or {@code super(...)}. */
    private static boolean constructs(JCStatement s) {
        return s instanceof JCExpressionStatement e && e.expr instanceof JCMethodInvocation m && TreeInfo.name(m.meth) != null
                && (TreeInfo.name(m.meth).contentEquals("this") || TreeInfo.name(m.meth).contentEquals("super"));
    }

    private void call(MethodSymbol m, boolean direct) {
        if (!classes.containsKey(m.owner)) {
            stacks |= m.owner.getQualifiedName().contentEquals("java.util.Stack");
            sets |= m.owner.getQualifiedName().contentEquals("java.lang.System") && m.name.toString().startsWith("setProp");
            if (JavaFrontend.elements.getTypeElement(ClassLowering.COLLECTION) instanceof ClassSymbol base && m.owner.isInterface()
                    && called.add(m)) {
                // It can be a collection of the program that is asked.
                for (ClassSymbol c : classes.keySet()) {
                    if (c.isSubClass(base, JavaFrontend.types) && c.isSubClass(m.owner, JavaFrontend.types)) {
                        for (Type t : JavaFrontend.types.closure(c.type)) {
                            for (Symbol s : classes.containsKey(t.tsym) ? t.tsym.members().getSymbolsByName(m.name) : List.<Symbol>of()) {
                                if (s instanceof MethodSymbol o && Lowering.stands(o, m, c.type)) {
                                    call(o, false);
                                }
                            }
                        }
                    }
                }
            }
            return;
        }
        ClassSymbol owner = (ClassSymbol) m.owner;
        if (m.isStatic()) {
            initialize(owner);
        }
        if (m.isStatic() || m.isConstructor() || direct || (m.flags() & Flags.PRIVATE) != 0) {
            reach(m);
            return;
        }
        if (!called.add(m)) {
            return;
        }
        if (owner.isInterface()) {
            // A lambda of the interface has the interface's own versions of its other methods.
            reach(m);
        }
        for (ClassSymbol c : List.copyOf(created)) {
            dispatch(m, c);
        }
    }

    /** The version of the method that objects of the class have, or null. */
    static MethodSymbol version(MethodSymbol m, ClassSymbol c) {
        MethodSymbol found = m.implementation(c, JavaFrontend.types, false);
        if (found != null && !found.owner.isInterface()) {
            return found;
        }
        // Of the interfaces' versions, the one of the interface that extends the others.
        for (Type t : JavaFrontend.types.closure(c.type)) {
            for (Symbol s : t.tsym.members().getSymbolsByName(m.name)) {
                if (s instanceof MethodSymbol o && o.owner.isInterface() && (o.flags() & Flags.DEFAULT) != 0
                        && (o == m || o.overrides(m, c, JavaFrontend.types, false))
                        && (found == null || o.owner.isSubClass(found.owner, JavaFrontend.types))) {
                    found = o;
                }
            }
        }
        return found;
    }

    private void dispatch(MethodSymbol m, ClassSymbol c) {
        if (c.isSubClass(m.owner, JavaFrontend.types) && version(m, c) instanceof MethodSymbol found) {
            reach(found);
            kinds.runs(m, found);
        }
    }

    /** Some code makes an object of the class. */
    private void create(ClassSymbol c) {
        if (!classes.containsKey(c) || !created.add(c)) {
            return;
        }
        initialize(c);
        kinds.create(c);
        Symbol list = Stream.of(ClassLowering.LIST, ClassLowering.COLLECTION).map(JavaFrontend.elements::getTypeElement)
                .filter(l -> l != null && c.isSubClass((ClassSymbol) l, JavaFrontend.types)).map(l -> (ClassSymbol) l).findFirst().orElse(null);
        if (list != null && list.getQualifiedName().contentEquals(ClassLowering.COLLECTION)) {
            call(ClassLowering.member(list, "all"), false);
            call(ClassLowering.member(list, "iterator"), false);
            list = c;
        }
        for (Type t : JavaFrontend.types.closure(c.type)) {
            if (!(t.tsym instanceof ClassSymbol s)) {
                continue;
            }
            if (classes.containsKey(s)) {
                construct(s);
                continue;
            }
            if (list != null && s.isInterface() && list.isSubClass(s, JavaFrontend.types)) {
                // The library gets what is in the list, and not the list.
                continue;
            }
            for (Symbol m : s.members().getSymbols()) {
                if (m instanceof MethodSymbol o && !o.isStatic() && !o.isConstructor()
                        && version(o, c) instanceof MethodSymbol found) {
                    reach(found);
                    if (has(found.owner)) {
                        kinds.outside(o, found);
                    }
                }
            }
        }
        for (MethodSymbol m : List.copyOf(called)) {
            dispatch(m, c);
        }
    }

    /** The first values of the class's fields and the code beside its constructors. */
    private void construct(ClassSymbol c) {
        if (!constructed.add(c)) {
            return;
        }
        for (JCTree def : classes.get(c).defs) {
            if (def instanceof JCVariableDecl v && !v.sym.isStatic() && v.init != null && !broken.contains(v)) {
                work.add(v);
            } else if (def instanceof JCBlock b && !b.isStatic() && !broken.contains(b)) {
                work.add(b);
            }
        }
    }

    private void initialize(ClassSymbol c) {
        if (!classes.containsKey(c) || !initialized.add(c)) {
            return;
        }
        if (JavaFrontend.types.supertype(c.type).tsym instanceof ClassSymbol s) {
            initialize(s);
        }
        for (JCTree def : classes.get(c).defs) {
            if (def instanceof JCBlock b && b.isStatic() && !broken.contains(b) || def instanceof JCVariableDecl v && (v.sym.flags() & Flags.ENUM) != 0) {
                work.add(def);
            }
        }
    }

    private void field(VarSymbol named) {
        VarSymbol v = (VarSymbol) named.baseSymbol();
        if (!classes.containsKey(v.owner)) {
            return;
        }
        if (v.isStatic() && v.getConstValue() == null) {
            initialize((ClassSymbol) v.owner);
        }
        if (fields.add(v) && v.isStatic() && variables.get(v) != null && variables.get(v).init != null
                && !broken.contains(variables.get(v))) {
            work.add(variables.get(v));
        }
    }

    @Override
    public void visitClassDef(JCClassDecl tree) {
        // A class inside a method: its code is reached through the class's own use.
    }

    @Override
    public void visitIdent(JCIdent tree) {
        if (tree.sym instanceof VarSymbol v) {
            field(v);
        }
    }

    @Override
    public void visitSelect(JCFieldAccess tree) {
        super.visitSelect(tree);
        if (tree.sym instanceof VarSymbol v) {
            field(v);
        }
    }

    @Override
    public void visitApply(JCMethodInvocation tree) {
        super.visitApply(tree);
        if (TreeInfo.symbol(tree.meth) instanceof MethodSymbol m) {
            boolean isSuper = TreeInfo.skipParens(tree.meth) instanceof JCFieldAccess s && TreeInfo.name(s.selected) != null
                    && TreeInfo.name(s.selected).contentEquals("super");
            kinds.arguments((MethodSymbol) m.baseSymbol(), tree.args, tree.varargsElement != null);
            call((MethodSymbol) m.baseSymbol(), isSuper);
            if (m.name.contentEquals("toCollection") && JavaFrontend.elements.getTypeElement(ClassLowering.LIST) instanceof ClassSymbol list) {
                // What collects into a list of the program fills it.
                call(ClassLowering.added(list), false);
            }
        }
    }

    @Override
    public void visitNewClass(JCNewClass tree) {
        super.visitNewClass(tree);
        if (tree.constructor instanceof MethodSymbol m) {
            kinds.arguments((MethodSymbol) m.baseSymbol(), tree.args, tree.varargsElement != null);
            call((MethodSymbol) m.baseSymbol(), true);
        }
        if (keeps(tree.type.tsym.getQualifiedName().toString()) && !tree.type.getTypeArguments().isEmpty()) {
            kept.add(JavaFrontend.types.erasure(tree.type.getTypeArguments().head).tsym);
        }
        create(tree.def != null ? tree.def.sym : (ClassSymbol) tree.type.tsym);
    }

    @Override
    public void visitReference(JCMemberReference tree) {
        super.visitReference(tree);
        kinds.reference(tree);
        if (tree.sym instanceof MethodSymbol m) {
            call((MethodSymbol) m.baseSymbol(), tree.kind == JCMemberReference.ReferenceKind.SUPER);
            if (m.isConstructor() && !tree.expr.type.hasTag(TypeTag.ARRAY)) {
                create((ClassSymbol) m.owner);
            }
        }
    }
}
