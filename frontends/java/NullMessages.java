import com.sun.tools.javac.api.JavacTaskImpl;
import com.sun.tools.javac.code.Flags;
import com.sun.tools.javac.code.Kinds.Kind;
import com.sun.tools.javac.code.Symbol;
import com.sun.tools.javac.code.Symbol.*;
import com.sun.tools.javac.code.Symtab;
import com.sun.tools.javac.code.Type;
import com.sun.tools.javac.code.TypeTag;
import com.sun.tools.javac.code.Types;
import com.sun.tools.javac.comp.AttrContext;
import com.sun.tools.javac.comp.Env;
import com.sun.tools.javac.main.JavaCompiler;
import com.sun.tools.javac.tree.JCTree;
import com.sun.tools.javac.tree.JCTree.*;
import com.sun.tools.javac.tree.TreeInfo;
import com.sun.tools.javac.tree.TreeScanner;
import com.sun.tools.javac.util.Pair;
import java.io.*;
import java.net.URI;
import java.nio.charset.StandardCharsets;
import java.util.*;
import java.util.stream.Collectors;
import javax.tools.*;

/**
 * What the JVM says when a value that the program needs is missing: {@code Cannot invoke
 * "String.length()" because "<local1>" is null}. It describes the class file, so the program is
 * compiled a second time, by javac's own code generator, and the messages are read off the trees
 * that it wrote the code from, with the slots it gave the locals. Without {@code -g} a class file
 * has no names of locals.
 */
final class NullMessages {
    /** How deep the JVM follows where a value came from. */
    static final int DEPTH = 5;

    private final Types types;
    private final Symtab symbols;
    /** The message for the value that is written at a place of a file, if it is missing. */
    private final Map<String, String> messages = new HashMap<>();

    private NullMessages(JavacTaskImpl task) {
        types = Types.instance(task.getContext());
        symbols = Symtab.instance(task.getContext());
    }

    /** The message for the value of {@code e}, or null if it is not known. */
    static String of(Map<String, String> messages, JCCompilationUnit unit, JCExpression e) {
        return messages.get(key(unit, TreeInfo.skipParens(e).pos));
    }

    private static String key(JCCompilationUnit unit, int pos) {
        return unit.sourcefile.getName() + ":" + pos;
    }

    static Map<String, String> read(List<File> files, String classpath) throws Exception {
        JavaCompiler compiler;
        javax.tools.JavaCompiler tool = ToolProvider.getSystemJavaCompiler();
        StandardJavaFileManager standard = tool.getStandardFileManager(d -> {}, Locale.ROOT, StandardCharsets.UTF_8);
        JavaFileManager discarding = new ForwardingJavaFileManager<JavaFileManager>(standard) {
            @Override
            public JavaFileObject getJavaFileForOutput(Location at, String name, JavaFileObject.Kind kind, FileObject sibling) {
                return new SimpleJavaFileObject(URI.create("none:///" + name.replace('.', '/') + kind.extension), kind) {
                    @Override
                    public OutputStream openOutputStream() {
                        return OutputStream.nullOutputStream();
                    }
                };
            }
        };
        List<String> options = new ArrayList<>(List.of("-Xlint:none", "-proc:none"));
        if (classpath != null) {
            options.addAll(List.of("-classpath", classpath));
        }
        JavacTaskImpl task = (JavacTaskImpl) tool.getTask(null, discarding, d -> {}, options, null,
                standard.getJavaFileObjectsFromFiles(files));
        task.parse();
        task.enter();
        compiler = JavaCompiler.instance(task.getContext());
        NullMessages out = new NullMessages(task);
        Queue<Pair<Env<AttrContext>, JCClassDecl>> lowered = compiler.desugar(compiler.flow(compiler.attribute(compiler.todo)));
        // The generator moves the initializers of fields into the constructors.
        record Body(JCCompilationUnit unit, JCClassDecl c, JCTree def) {}
        List<Body> bodies = new ArrayList<>();
        for (Pair<Env<AttrContext>, JCClassDecl> p : lowered) {
            for (JCTree def : p.snd.defs) {
                bodies.add(new Body(p.fst.toplevel, p.snd, def));
            }
        }
        compiler.generate(lowered);
        for (Body b : bodies) {
            out.new Reader(b.unit, b.c.sym, b.def).scan(b.def);
        }
        return out.messages;
    }

    private static String shown(String name) {
        return name.equals("java.lang.Object") ? "Object" : name.equals("java.lang.String") ? "String" : name;
    }

    private String shown(Type t) {
        Type e = types.erasure(t);
        return e instanceof Type.ArrayType a ? shown(a.elemtype) + "[]"
                : e.isPrimitive() ? e.toString() : shown(e.tsym.flatName().toString());
    }

    /** Reads one member of a class. */
    private final class Reader extends TreeScanner {
        final JCCompilationUnit unit;
        final ClassSymbol self;
        final List<VarSymbol> params = new ArrayList<>();
        /** The parameters that hold something else by now, which the JVM calls locals. */
        Set<Symbol> written = new HashSet<>();
        /** What javac's own variables hold: the array of a loop, the text of a switch. */
        final Map<Symbol, JCExpression> made = new HashMap<>();

        Reader(JCCompilationUnit unit, ClassSymbol self, JCTree def) {
            this.unit = unit;
            this.self = self;
            if (def instanceof JCMethodDecl m) {
                m.params.forEach(p -> params.add(p.sym));
            }
        }

        void needs(JCExpression value, String what) {
            JCExpression bare = bare(value);
            String because = because(bare);
            String message = because == null ? what : what + " because " + because + " is null";
            messages.putIfAbsent(key(unit, bare.pos), message);
            if (bare instanceof JCIdent id && made.containsKey(id.sym)) {
                messages.putIfAbsent(key(unit, bare(made.get(id.sym)).pos), message);
            }
        }

        private JCExpression bare(JCExpression e) {
            return switch (e) {
                case JCParens p -> bare(p.expr);
                case JCTypeCast c when !c.type.isPrimitive() -> bare(c.expr);
                default -> e;
            };
        }

        private String because(JCExpression e) {
            if (source(e) instanceof JCMethodInvocation m) {
                return "the return value of \"" + method(m) + "\"";
            }
            String from = from(e, DEPTH);
            return from == null ? null : "\"" + from + "\"";
        }

        /** What put the value on the stack. */
        private JCExpression source(JCExpression e) {
            JCExpression b = bare(e);
            return b instanceof JCAssign a ? source(a.rhs) : b;
        }

        private String from(JCExpression e, int depth) {
            if (depth <= 0) {
                return null;
            }
            return switch (source(e)) {
                case JCLiteral l when l.typetag == TypeTag.BOT -> "null";
                case JCLiteral l when l.typetag == TypeTag.INT || l.typetag == TypeTag.CHAR || l.typetag == TypeTag.SHORT
                        || l.typetag == TypeTag.BYTE || l.typetag == TypeTag.BOOLEAN -> {
                    int n = ((Number) l.value).intValue();
                    yield n >= Short.MIN_VALUE && n <= Short.MAX_VALUE ? Integer.toString(n) : null;
                }
                case JCIdent id when id.name.contentEquals("this") || id.name.contentEquals("super") -> "this";
                case JCIdent id when id.sym instanceof VarSymbol v && v.owner.kind == Kind.TYP ->
                        (v.isStatic() ? shown(self.flatName().toString()) : "this") + "." + v.name;
                case JCIdent id when id.sym instanceof VarSymbol v -> local(v);
                // A step of a local is an instruction apart from the one that has its value.
                case JCUnary u when u.arg instanceof JCIdent id && id.sym instanceof VarSymbol v && v.owner.kind != Kind.TYP
                        && v.type.hasTag(TypeTag.INT) && (u.hasTag(JCTree.Tag.POSTINC) || u.hasTag(JCTree.Tag.POSTDEC)
                        || u.hasTag(JCTree.Tag.PREINC) || u.hasTag(JCTree.Tag.PREDEC)) -> local(v);
                case JCFieldAccess s when s.sym instanceof VarSymbol v && v.isStatic() ->
                        shown(types.erasure(s.selected.type).tsym.flatName().toString()) + "." + v.name;
                case JCFieldAccess s when s.sym instanceof VarSymbol v && v != symbols.lengthVar -> {
                    String of = from(s.selected, depth - 1);
                    yield (of == null ? "" : of + ".") + v.name;
                }
                case JCMethodInvocation m -> method(m);
                case JCArrayAccess a -> {
                    String of = from(a.indexed, depth - 1);
                    String at = from(a.index, depth);
                    yield (of == null ? "<array>" : of) + "[" + (at == null ? "..." : at) + "]";
                }
                default -> null;
            };
        }

        private String local(VarSymbol v) {
            int n = params.indexOf(v);
            return n >= 0 && !written.contains(v) ? "<parameter" + (n + 1) + ">" : "<local" + v.adr + ">";
        }

        /** The method as the class file names it: by the class of what it is called on. */
        private String method(JCMethodInvocation m) {
            MethodSymbol sym = (MethodSymbol) TreeInfo.symbol(m.meth);
            Symbol owner = sym.owner;
            if (owner != symbols.objectType.tsym) {
                Type site = m.meth instanceof JCFieldAccess s ? types.erasure(s.selected.type) : self.type;
                if (!site.hasTag(TypeTag.ARRAY) && !(m.meth instanceof JCFieldAccess s && TreeInfo.name(s.selected) != null
                        && TreeInfo.name(s.selected).contentEquals("super"))) {
                    owner = site.tsym;
                }
            }
            return shown(owner.flatName().toString()) + "." + sym.name + "(" + types.erasure(sym.type).getParameterTypes().stream()
                    .map(NullMessages.this::shown).collect(Collectors.joining(", ")) + ")";
        }

        @Override
        public void visitVarDef(JCVariableDecl v) {
            super.visitVarDef(v);
            if (v.init != null && (v.sym.flags() & Flags.SYNTHETIC) != 0) {
                made.put(v.sym, v.init);
            }
        }

        @Override
        public void visitApply(JCMethodInvocation m) {
            super.visitApply(m);
            if (m.meth instanceof JCFieldAccess s && s.sym instanceof MethodSymbol f && !f.isStatic()) {
                needs(s.selected, "Cannot invoke \"" + method(m) + "\"");
            }
        }

        @Override
        public void visitSelect(JCFieldAccess s) {
            super.visitSelect(s);
            if (s.sym instanceof VarSymbol v && !v.isStatic()) {
                needs(s.selected, v == symbols.lengthVar ? "Cannot read the array length" : "Cannot read field \"" + v.name + "\"");
            }
        }

        @Override
        public void visitIndexed(JCArrayAccess a) {
            super.visitIndexed(a);
            needs(a.indexed, "Cannot load from " + kind(a) + " array");
        }

        private String kind(JCArrayAccess a) {
            Type of = a.type;
            return !of.isPrimitive() ? "object" : of.hasTag(TypeTag.BYTE) || of.hasTag(TypeTag.BOOLEAN) ? "byte/boolean" : of.toString();
        }

        @Override
        public void visitAssign(JCAssign a) {
            JCExpression to = bare(a.lhs);
            switch (to) {
                case JCFieldAccess s when s.sym instanceof VarSymbol v && !v.isStatic() -> {
                    scan(s.selected);
                    scan(a.rhs);
                    needs(s.selected, "Cannot assign field \"" + v.name + "\"");
                }
                case JCArrayAccess e -> {
                    scan(e.indexed);
                    scan(e.index);
                    scan(a.rhs);
                    needs(e.indexed, "Cannot store to " + kind(e) + " array");
                }
                default -> {
                    super.visitAssign(a);
                    write(to);
                }
            }
        }

        private void write(JCExpression to) {
            if (bare(to) instanceof JCIdent id) {
                written.add(id.sym);
            }
        }

        @Override
        public void visitAssignop(JCAssignOp a) {
            super.visitAssignop(a);
            write(a.lhs);
        }

        @Override
        public void visitUnary(JCUnary u) {
            super.visitUnary(u);
            if (u.getTag().isIncOrDecUnaryOp()) {
                write(u.arg);
            }
        }

        @Override
        public void visitThrow(JCThrow t) {
            super.visitThrow(t);
            needs(t.expr, "Cannot throw exception");
        }

        @Override
        public void visitSynchronized(JCSynchronized s) {
            super.visitSynchronized(s);
            needs(s.lock, "Cannot enter synchronized block");
        }

        /** What one of the branches writes is not written yet where the others run. */
        private void branches(List<? extends JCTree> branches) {
            Set<Symbol> before = written;
            Set<Symbol> after = new HashSet<>(before);
            for (JCTree b : branches) {
                written = new HashSet<>(before);
                scan(b);
                after.addAll(written);
            }
            written = after;
        }

        @Override
        public void visitIf(JCIf i) {
            scan(i.cond);
            branches(i.elsepart == null ? List.of(i.thenpart) : List.of(i.thenpart, i.elsepart));
        }

        @Override
        public void visitConditional(JCConditional c) {
            scan(c.cond);
            branches(List.of(c.truepart, c.falsepart));
        }

        /** What a loop writes is written when it comes around. */
        private void around(JCTree... parts) {
            for (JCTree part : parts) {
                new TreeScanner() {
                    @Override
                    public void visitAssign(JCAssign a) {
                        super.visitAssign(a);
                        write(a.lhs);
                    }

                    @Override
                    public void visitAssignop(JCAssignOp a) {
                        super.visitAssignop(a);
                        write(a.lhs);
                    }

                    @Override
                    public void visitUnary(JCUnary u) {
                        super.visitUnary(u);
                        if (u.getTag().isIncOrDecUnaryOp()) {
                            write(u.arg);
                        }
                    }
                }.scan(part);
            }
        }

        @Override
        public void visitForLoop(JCForLoop f) {
            scan(f.init);
            around(f.cond, f.body);
            f.step.forEach(this::around);
            super.visitForLoop(f);
        }

        @Override
        public void visitWhileLoop(JCWhileLoop w) {
            around(w.cond, w.body);
            super.visitWhileLoop(w);
        }

        @Override
        public void visitDoLoop(JCDoWhileLoop w) {
            around(w.cond, w.body);
            super.visitDoLoop(w);
        }
    }
}
