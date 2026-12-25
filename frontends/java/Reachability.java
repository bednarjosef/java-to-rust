import com.sun.tools.javac.code.Flags;
import com.sun.tools.javac.code.Symbol;
import com.sun.tools.javac.code.Symbol.*;
import com.sun.tools.javac.code.Type;
import com.sun.tools.javac.code.TypeTag;
import com.sun.tools.javac.tree.JCTree;
import com.sun.tools.javac.tree.JCTree.*;
import com.sun.tools.javac.tree.TreeInfo;
import java.util.*;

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
    /** What the lists hold that are made as a {@code CopyOnWriteArrayList}, or a set like it. */
    private final Set<Symbol> kept = new HashSet<>();
    private final Deque<JCTree> work = new ArrayDeque<>();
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
        }
    }

    private void reach(MethodSymbol m) {
        if (!methods.add(m) || !declarations.containsKey(m)) {
            return;
        }
        JCMethodDecl tree = declarations.get(m);
        if (tree.body != null && !broken.contains(tree)) {
            work.add(tree.body);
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
        }
    }

    /** Some code makes an object of the class. */
    private void create(ClassSymbol c) {
        if (!classes.containsKey(c) || !created.add(c)) {
            return;
        }
        initialize(c);
        for (Type t : JavaFrontend.types.closure(c.type)) {
            if (!(t.tsym instanceof ClassSymbol s)) {
                continue;
            }
            if (classes.containsKey(s)) {
                construct(s);
                continue;
            }
            for (Symbol m : s.members().getSymbols()) {
                if (m instanceof MethodSymbol o && !o.isStatic() && !o.isConstructor()
                        && version(o, c) instanceof MethodSymbol found) {
                    reach(found);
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
                work.add(v.init);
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
            work.add(variables.get(v).init);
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
            call((MethodSymbol) m.baseSymbol(), isSuper);
        }
    }

    @Override
    public void visitNewClass(JCNewClass tree) {
        super.visitNewClass(tree);
        if (tree.constructor instanceof MethodSymbol m) {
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
        if (tree.sym instanceof MethodSymbol m) {
            call((MethodSymbol) m.baseSymbol(), tree.kind == JCMemberReference.ReferenceKind.SUPER);
            if (m.isConstructor() && !tree.expr.type.hasTag(TypeTag.ARRAY)) {
                create((ClassSymbol) m.owner);
            }
        }
    }
}
