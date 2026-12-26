import com.sun.tools.javac.code.Symbol.*;
import com.sun.tools.javac.code.*;
import com.sun.tools.javac.tree.JCTree.*;
import com.sun.tools.javac.tree.*;
import com.sun.tools.javac.util.ListBuffer;
import java.io.File;
import java.io.IOException;
import java.nio.file.*;
import java.util.*;
import java.util.regex.Pattern;
import java.util.stream.Collectors;

/**
 * Methods of library classes that the front end has in Java of our own, for those that Core has no
 * operation for: {@code library/java/lang/IntegerMethods.java} has some of {@code java.lang.Integer}.
 * Each is a static method, which gets the object first where the library's method has one. A call of
 * the library's method becomes a call of ours, which is then translated like the program's own.
 */
final class Methods {
    private static final String SUFFIX = "Methods";
    private static final Pattern DECLARED = Pattern.compile("^    public static .*?\\b(\\w+)\\(", Pattern.MULTILINE);

    /** The files, by the class whose methods they have. */
    private final Map<String, Path> files = new TreeMap<>();

    static boolean has(String name) {
        return name.endsWith(SUFFIX);
    }

    void add(String name, Path file) {
        files.put(name.substring(0, name.length() - SUFFIX.length()), file);
    }

    /** The files with methods whose names are in the program's text. */
    List<File> needed(Collection<String> texts) throws IOException {
        List<File> found = new ArrayList<>();
        for (Path file : files.values()) {
            Pattern names = Pattern.compile("\\b(" + DECLARED.matcher(Files.readString(file)).results().map(m -> m.group(1)).distinct()
                    .collect(Collectors.joining("|")) + ")\\b");
            if (texts.stream().anyMatch(t -> names.matcher(t).find())) {
                found.add(file.toFile());
            }
        }
        return found;
    }

    /** Makes the program's code, which javac has given its types, call the methods here. */
    void use(Collection<JCCompilationUnit> units) {
        Map<ClassSymbol, ClassSymbol> ours = new LinkedHashMap<>();
        for (String name : files.keySet()) {
            ClassSymbol here = JavaFrontend.elements.getTypeElement(Library.PREFIX + name + SUFFIX);
            if (here != null && units.stream().anyMatch(u -> u.defs.stream().anyMatch(d -> d instanceof JCClassDecl c && c.sym == here))) {
                ours.put(JavaFrontend.elements.getTypeElement(name), here);
            }
        }
        if (ours.isEmpty()) {
            return;
        }
        var maker = JavaFrontend.maker;
        for (JCCompilationUnit unit : units) {
            new com.sun.tools.javac.tree.TreeScanner() {
                @Override
                public void visitApply(JCMethodInvocation m) {
                    super.visitApply(m);
                    JCExpression called = TreeInfo.skipParens(m.meth);
                    if (!(TreeInfo.symbol(called) instanceof MethodSymbol sym)) {
                        return;
                    }
                    JCExpression on = sym.isStatic() || !(called instanceof JCFieldAccess of) ? null : of.selected;
                    if (!sym.isStatic() && (on == null || on.type == null || "super".contentEquals(String.valueOf(TreeInfo.name(on))))) {
                        return;
                    }
                    MethodSymbol own = LibraryCalls.takes(sym, on, m.args) ? null : counterpart(ours, sym, on == null ? null : on.type);
                    if (own != null) {
                        List<Type> given = new ArrayList<>(on == null ? List.of() : List.of(on.type));
                        given.addAll(called.type.getParameterTypes());
                        JCExpression meth = maker.at(m.pos).QualIdent(own);
                        meth.type = instance(own, given, called.type.getReturnType());
                        m.args = on == null ? m.args : m.args.prepend(on);
                        m.meth = meth;
                        m.typeargs = com.sun.tools.javac.util.List.nil();
                    }
                }

                @Override
                public void visitReference(JCMemberReference r) {
                    super.visitReference(r);
                    if (r.sym instanceof MethodSymbol sym && (sym.isStatic() || r.kind == JCMemberReference.ReferenceKind.UNBOUND)) {
                        MethodSymbol own = counterpart(ours, sym, sym.isStatic() ? null : r.expr.type);
                        if (own != null) {
                            r.expr = maker.at(r.pos).QualIdent(own.owner);
                            r.sym = own;
                            r.kind = JCMemberReference.ReferenceKind.STATIC;
                            r.referentType = own.type.getTypeArguments().isEmpty() ? own.type : null;
                        }
                    }
                }
            }.scan(unit);
        }
    }

    /** Our version of a library's method, or null. */
    private static MethodSymbol counterpart(Map<ClassSymbol, ClassSymbol> ours, MethodSymbol sym, Type on) {
        Types types = JavaFrontend.types;
        if (sym.isConstructor() || !(sym.owner instanceof ClassSymbol owner) || !owner.packge().getQualifiedName().toString().startsWith("java.")) {
            return null;
        }
        // The two have the same functions.
        String name = owner.getQualifiedName().contentEquals("java.lang.StrictMath") ? "java.lang.Math" : owner.getQualifiedName().toString();
        for (var e : ours.entrySet()) {
            Type stands = types.erasure(e.getKey().type);
            // The two builders have the same methods.
            boolean builder = on != null && on.tsym.getQualifiedName().contentEquals("java.lang.StringBuffer")
                    && e.getKey().getQualifiedName().contentEquals("java.lang.StringBuilder");
            if (on == null ? !e.getKey().getQualifiedName().contentEquals(name) : !builder && !types.isSubtype(types.erasure(on), stands)) {
                continue;
            }
            List<Type> params = new ArrayList<>(on == null ? List.of() : List.of(stands));
            sym.type.getParameterTypes().forEach(p -> params.add(types.erasure(p)));
            for (Symbol s : e.getValue().members().getSymbolsByName(sym.name)) {
                if (s instanceof MethodSymbol own && own.isStatic() && own.type.getParameterTypes().size() == params.size()) {
                    List<Type> declared = own.type.getParameterTypes().stream().map(types::erasure).toList();
                    boolean same = true;
                    for (int i = 0; i < params.size(); i++) {
                        same &= types.isSameType(declared.get(i), params.get(i));
                    }
                    if (same) {
                        return own;
                    }
                }
            }
        }
        return null;
    }

    /** The type of a generic method where it is called with arguments of these types. */
    private static Type instance(MethodSymbol own, List<Type> given, Type result) {
        Types types = JavaFrontend.types;
        if (own.type.getTypeArguments().isEmpty()) {
            return own.type;
        }
        Map<Symbol, Type> found = new LinkedHashMap<>();
        List<Type> declared = new ArrayList<>(own.type.getParameterTypes());
        declared.add(own.type.getReturnType());
        List<Type> actual = new ArrayList<>(given);
        actual.add(result);
        for (int i = 0; i < declared.size(); i++) {
            Type as = declared.get(i).tsym instanceof ClassSymbol c && !actual.get(i).isPrimitive() ? types.asSuper(actual.get(i), c) : actual.get(i);
            ListBuffer<Type> from = new ListBuffer<>();
            ListBuffer<Type> to = new ListBuffer<>();
            try {
                types.adapt(declared.get(i), as == null ? actual.get(i) : as, from, to);
            } catch (Types.AdaptFailure e) {
                continue;
            }
            for (var f = from.toList(); f.nonEmpty() && to.nonEmpty(); f = f.tail) {
                found.putIfAbsent(f.head.tsym, types.wildUpperBound(to.next()));
            }
        }
        var from = com.sun.tools.javac.util.List.<Type>nil();
        var to = com.sun.tools.javac.util.List.<Type>nil();
        for (Type t : own.type.getTypeArguments()) {
            from = from.append(t);
            to = to.append(found.getOrDefault(t.tsym, JavaFrontend.symbols.objectType));
        }
        return types.subst(own.type.asMethodType(), from, to);
    }
}
