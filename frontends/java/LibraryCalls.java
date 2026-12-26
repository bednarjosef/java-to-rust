import com.sun.tools.javac.code.*;
import com.sun.tools.javac.code.Symbol.*;
import com.sun.tools.javac.tree.JCTree;
import com.sun.tools.javac.tree.JCTree.*;
import com.sun.tools.javac.tree.TreeInfo;
import java.util.*;

/** Calls of the library that are several operations, or none at all. */
final class LibraryCalls {
    private final ClassLowering to;
    private final JCTree at;

    LibraryCalls(ClassLowering to, JCTree at) {
        this.to = to;
        this.at = at;
    }

    /** Whether {@link #lowered} knows the call, so that no method of {@link Methods} has to stand for it. */
    static boolean takes(MethodSymbol method, JCExpression on, List<JCExpression> given) {
        return switch (method.name.toString()) {
            case "regionMatches" -> on != null && steady(on) && given.subList(given.size() - 4, given.size()).stream().allMatch(LibraryCalls::steady);
            case "isValidCodePoint" -> steady(given.getFirst());
            case "setAll" -> filled(given);
            case "forName", "isSupported" -> method.owner.getQualifiedName().contentEquals("java.nio.charset.Charset")
                    && given.getFirst().type.constValue() != null;
            default -> false;
        };
    }

    /** Whether {@code Arrays.setAll(a, i -> ..)} is a loop over the array. */
    static boolean filled(List<JCExpression> given) {
        return given.getLast() instanceof JCLambda each && each.body instanceof JCExpression && steady(given.getFirst());
    }

    /** What the call is, with the receiver first in {@code args}, if it has one; or null where it is nothing special. */
    String lowered(ClassSymbol owner, String name, JCExpression site, List<String> args, List<JCExpression> given, Type result) {
        return switch (owner.getQualifiedName().toString()) {
            case "java.lang.System" -> name.equals("getProperty") ? property(args, given, result) : null;
            case "java.lang.String" -> name.equals("regionMatches") ? region(site, args, given) : counted(name, args);
            case "java.lang.StringBuilder", "java.lang.StringBuffer", "java.lang.AbstractStringBuilder", "java.lang.CharSequence" -> counted(name, args);
            case "java.lang.Character" -> character(name, args, given);
            default -> null;
        };
    }

    // ---- System

    /** What the JVM says of itself, which a port knows nothing of. */
    private static final List<String> OWN = List.of("java.", "sun.", "jdk.", "os.version", "user.language", "user.country", "std");

    /** Those of these that are never there, or that are about the machine. */
    private static final Set<String> OTHERS = Set.of("java.ext.dirs", "java.endorsed.dirs", "sun.boot.class.path", "java.io.tmpdir");

    /** What every machine says. */
    private static final Set<String> ALWAYS = Set.of("line.separator", "file.separator", "path.separator", "user.dir", "user.home",
            "java.io.tmpdir", "os.name", "os.arch", "file.encoding", "native.encoding");

    /** What is known of the machine, or an option of the JVM sets. */
    private String property(List<String> args, List<JCExpression> given, Type result) {
        if (to.all.reached.sets() || given.getFirst().type.constValue() instanceof String name
                && OWN.stream().anyMatch(name::startsWith) && !OTHERS.contains(name)) {
            return null;
        }
        String kind = to.type(result);
        String known = to.op(kind, at, "sys.property", args.subList(0, 1));
        if (given.size() < 2 || given.getFirst().type.constValue() instanceof String name && ALWAYS.contains(name)) {
            return known;
        }
        String may = to.op(Json.tuple("Opt", kind), at, "opt.of_nullable", List.of(known));
        return to.op(kind, at, "opt.or_else", List.of(may, args.get(1)));
    }

    // ---- texts

    /** Every character is a whole one here: as many as there are places. */
    private String counted(String name, List<String> args) {
        Type number = JavaFrontend.symbols.intType;
        return switch (name) {
            case "codePointCount" -> args.size() == 3 ? binary("Sub", number, args.get(2), args.get(1)) : null;
            case "offsetByCodePoints" -> args.size() == 3 ? binary("Add", number, args.get(1), args.get(2)) : null;
            case "codePointBefore" -> args.size() != 2 ? null : to.convert(to.op(JavaFrontend.symbols.charType, at, "str.char_at",
                    List.of(args.get(0), binary("Sub", number, args.get(1), to.literal(1, number, at)))), JavaFrontend.symbols.charType, number, at);
            default -> null;
        };
    }

    /** {@code a.regionMatches(from, b, other, count)}, with what it is done on first, and whether upper case matters. */
    private String region(JCExpression site, List<String> args, List<JCExpression> given) {
        boolean says = given.size() == 5;
        List<JCExpression> plain = given.subList(says ? 1 : 0, given.size());
        if (!plain.stream().allMatch(LibraryCalls::steady) || !steady(site)) {
            return null;
        }
        String text = args.getFirst();
        String from = args.get(says ? 2 : 1);
        String other = args.get(says ? 3 : 2);
        String start = args.get(says ? 4 : 3);
        String count = args.get(says ? 5 : 4);
        Type number = JavaFrontend.symbols.intType;
        boolean whole = plain.get(2).type.constValue() instanceof Integer i && i == 0
                && plain.get(1).type.constValue() instanceof String s && plain.get(3).type.constValue() instanceof Integer n && s.length() == n;
        List<String> tests = new ArrayList<>();
        String end = binary("Add", number, from, count);
        String last = binary("Add", number, start, count);
        if (!(plain.get(0).type.constValue() instanceof Integer i && i >= 0)) {
            tests.add(binary("Ge", null, from, to.literal(0, number, at)));
        }
        tests.add(binary("Le", null, end, length(text)));
        if (!(plain.get(2).type.constValue() instanceof Integer i && i >= 0)) {
            tests.add(binary("Ge", null, start, to.literal(0, number, at)));
        }
        if (!whole) {
            tests.add(binary("Le", null, last, length(other)));
        }
        String mine = to.op("\"Str\"", at, "str.sub", List.of(text, from, end));
        String its = whole ? other : to.op("\"Str\"", at, "str.sub", List.of(other, start, last));
        String same = to.op("\"Bool\"", at, "equals", List.of(mine, its));
        if (says) {
            String loose = to.op("\"Bool\"", at, "str.equals_ignore_case", List.of(mine, its));
            Object any = given.getFirst().type.constValue();
            same = any instanceof Integer i ? i != 0 ? loose : same
                    : to.expr("\"Bool\"", at, Json.node("Cond", "c", args.get(1), "t", loose, "e", same));
        }
        tests.add(same);
        return all(tests);
    }

    private String length(String text) {
        return to.op(JavaFrontend.symbols.intType, at, "str.len", List.of(text));
    }

    /** Whether the value is the same each time that it is asked for: a name, a number, or a sum of them. */
    static boolean steady(JCExpression e) {
        JCExpression bare = TreeInfo.skipParens(e);
        return bare instanceof JCLiteral || TreeInfo.symbol(bare) instanceof VarSymbol v && (bare instanceof JCIdent || v.isStatic())
                || bare instanceof JCBinary b && steady(b.lhs) && steady(b.rhs)
                || bare instanceof JCMethodInvocation m && m.args.isEmpty() && m.meth instanceof JCFieldAccess f
                        && (f.name.contentEquals("length") || f.name.contentEquals("size")) && steady(f.selected);
    }

    // ---- characters

    private String character(String name, List<String> args, List<JCExpression> given) {
        Type number = JavaFrontend.symbols.intType;
        if (name.equals("isValidCodePoint") && steady(given.getFirst())) {
            return all(List.of(binary("Ge", null, args.getFirst(), to.literal(0, number, at)),
                    binary("Le", null, args.getFirst(), to.literal(Character.MAX_CODE_POINT, number, at))));
        }
        return given.isEmpty() || given.getFirst().type.hasTag(TypeTag.ARRAY) ? null : counted(name, args);
    }

    // ---- parts

    /** An operator between two numbers; {@code type} is null for one that says yes or no. */
    private String binary(String op, Type type, String left, String right) {
        return to.expr(type == null ? "\"Bool\"" : to.type(type), at, Json.node("Binary", "op", Json.string(op), "l", left, "r", right));
    }

    private String all(List<String> tests) {
        return tests.stream().reduce((l, r) -> to.expr("\"Bool\"", at, Json.node("Logic", "and", "true", "l", l, "r", r))).orElseThrow();
    }
}
