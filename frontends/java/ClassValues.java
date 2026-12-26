import com.sun.tools.javac.code.*;
import com.sun.tools.javac.code.Symbol.*;
import com.sun.tools.javac.code.Type.*;
import com.sun.tools.javac.tree.JCTree;
import com.sun.tools.javac.tree.JCTree.*;
import com.sun.tools.javac.tree.TreeInfo;
import java.util.*;

/**
 * The classes that the program keeps in variables: an enum with a constant for each, which has a
 * method for each thing that is asked of them. {@code type.isInstance(node)}, where the program only
 * ever has {@code Leaf.class} and {@code Branch.class}, tests for the one or the other.
 */
final class ClassValues {
    static final String NAME = "java.lang.Class";
    private static final String TYPE = Json.tuple("Class", Json.string(NAME), "[]");

    private static final List<TypeTag> PRIMITIVES = List.of(TypeTag.BOOLEAN, TypeTag.CHAR, TypeTag.BYTE, TypeTag.SHORT, TypeTag.INT, TypeTag.LONG,
            TypeTag.FLOAT, TypeTag.DOUBLE);

    private final Lowering all;
    /** The constants, by the class that each stands for. */
    private final Map<String, String> names = new LinkedHashMap<>();
    private final Map<String, Type> types = new LinkedHashMap<>();
    /** What the program asks of a class that it keeps, by the method's name. */
    private final Set<String> asked = new TreeSet<>();
    /** The types that values have which are tested, and those of what is asked for its class, by the method's name. */
    private final Map<String, Type> tested = new TreeMap<>();
    private final Map<String, Type> sorted = new TreeMap<>();
    private boolean used;

    ClassValues(Lowering all) {
        this.all = all;
    }

    /** The type of a variable with a class in it. */
    String type() {
        used = true;
        return TYPE;
    }

    static boolean is(Type t) {
        return t != null && t.tsym instanceof ClassSymbol c && c.getQualifiedName().contentEquals(NAME);
    }

    /** Whether the code names the class outright: {@code Leaf.class}, {@code leaf.getClass()}. */
    static boolean direct(JCExpression e) {
        JCExpression bare = TreeInfo.skipParens(e);
        return bare instanceof JCFieldAccess s && s.name.contentEquals("class")
                || bare instanceof JCMethodInvocation m && m.args.isEmpty() && TreeInfo.name(m.meth).contentEquals("getClass");
    }

    /** A class that is named outright, as a value to keep. */
    String kept(ClassLowering in, JCExpression e) {
        JCExpression bare = TreeInfo.skipParens(e);
        if (bare instanceof JCFieldAccess literal) {
            return constant(in, literal.selected.type, e);
        }
        JCExpression of = ((JCMethodInvocation) bare).meth instanceof JCFieldAccess f ? f.selected : null;
        Type type = of == null ? in.self.type : of.type;
        if (!all.ours(type.tsym) || type.hasTag(TypeTag.TYPEVAR)) {
            used = true;
            return in.op(TYPE, e, "class_of", List.of(of == null ? in.self(e) : in.value(of)));
        }
        String method = "of" + ((ClassSymbol) type.tsym).name;
        method = unique(sorted, method, type);
        for (ClassSymbol c : objects(type)) {
            name(c.type);
        }
        used = true;
        return in.expr(TYPE, e, Json.node("Call", "class", Json.string(NAME), "on", "null", "method", Json.string(method + "/1"), "recv", "null",
                "args", Json.list(List.of(of == null ? in.self(e) : in.value(of))), "direct", "false", "targs", "[]"));
    }

    /** The classes that objects of the type have, those before others that extend them. */
    private List<ClassSymbol> objects(Type type) {
        List<ClassSymbol> out = new ArrayList<>();
        for (ClassSymbol c : all.classes.keySet()) {
            if (all.reached.created.contains(c) && c.isSubClass(type.tsym, JavaFrontend.types)) {
                int at = 0;
                while (at < out.size() && !c.isSubClass(out.get(at), JavaFrontend.types)) {
                    at++;
                }
                out.add(at, c);
            }
        }
        return out;
    }

    private String constant(ClassLowering in, Type type, JCTree at) {
        used = true;
        return in.expr(TYPE, at, Json.node("Enum", "class", Json.string(NAME), "name", Json.string(name(type))));
    }

    private String name(Type type) {
        Type of = JavaFrontend.types.erasure(type);
        String full = of.toString();
        return names.computeIfAbsent(full, f -> {
            types.put(f, of);
            Type part = of;
            String end = "";
            while (part instanceof ArrayType a) {
                part = a.elemtype;
                end += "Array";
            }
            String short_ = part.tsym.name.toString();
            if (short_.isEmpty()) {
                // A class without a name of its own.
                short_ = part.tsym.flatName().toString().replaceFirst("^.*\\.", "").replace("$", "");
            }
            String base = Character.toUpperCase(short_.charAt(0)) + short_.substring(1) + end;
            String name = base;
            for (int n = 2; names.containsValue(name); n++) {
                name = base + n;
            }
            return name;
        });
    }

    private static String unique(Map<String, Type> methods, String base, Type type) {
        String name = base;
        for (int n = 2; methods.containsKey(name) && methods.get(name).tsym != type.tsym; n++) {
            name = base + n;
        }
        methods.put(name, type);
        return name;
    }

    /** What a class is asked for, or null: {@code args} are of {@code given}. */
    String call(ClassLowering in, JCTree at, String receiver, JCExpression site, String name, List<String> args, List<Type> given, Type result) {
        boolean known = site != null && is(site.type) && site.type.getTypeArguments().size() == 1 && !open(site.type.getTypeArguments().head)
                && !all.reached.loose(site.type.getTypeArguments().head);
        if (known && LibraryCalls.steady(TreeInfo.skipParens(site)) || site != null && direct(site)) {
            Type of = site.type.getTypeArguments().head;
            if (name.equals("isInstance")) {
                return in.expr("\"Bool\"", at, Json.node("Is", "e", args.getFirst(), "class", in.type(of)));
            }
            if (name.equals("cast")) {
                return in.op(in.type(of), at, "class.cast", List.of(args.getFirst()));
            }
        }
        if (site == null || direct(site)) {
            return null;
        }
        String method;
        List<String> with = List.of();
        switch (name) {
            case "getName", "getSimpleName", "getTypeName" -> asked.add(method = name.equals("getTypeName") ? "getName" : name);
            case "isInstance" -> {
                Type type = given.getFirst();
                method = unique(tested, "isInstance" + (all.ours(type.tsym) ? type.tsym.name : ""), type);
                with = args;
            }
            default -> {
                return null;
            }
        }
        used = true;
        return in.expr(in.type(result), at, Json.node("Call", "class", Json.string(NAME), "on", TYPE, "method", Json.string(method + "/" + with.size()),
                "recv", receiver, "args", Json.list(with), "direct", "false", "targs", "[]"));
    }

    /** Whether the type says no more of a class than one that it is below. */
    static boolean open(Type t) {
        return t.hasTag(TypeTag.WILDCARD) || t instanceof CapturedType;
    }

    /** The enum, if the program keeps classes. */
    void emit(List<String> output) {
        if (!used) {
            return;
        }
        ClassLowering in = new ClassLowering(all, null, null);
        String self = in.expr(TYPE, null, "\"This\"");
        List<String> methods = new ArrayList<>();
        asked.add("toString");
        methods.add(in.method("<init>/0", "<init>", "Ctor", List.of(), TYPE, List.of(in.stmt(null, "\"Fields\"")), List.of(), 0));
        for (String name : asked) {
            Map<String, String> said = new LinkedHashMap<>();
            names.forEach((full, constant) -> {
                Type type = types.get(full);
                String text = switch (name) {
                    case "getSimpleName" -> type.hasTag(TypeTag.CLASS) ? type.tsym.name.toString() : full.substring(full.lastIndexOf('.') + 1);
                    case "getName" -> binary(type);
                    default -> (type.isPrimitive() ? "" : type.tsym.isInterface() ? "interface " : "class ") + binary(type);
                };
                said.put(constant, in.expr("\"Str\"", null, Json.tuple("Str", Json.string(text))));
            });
            methods.add(chosen(in, self, name, name + "/0", List.of(), "\"Str\"", said));
        }
        tested.forEach((name, type) -> {
            String of = in.type(type);
            Map<String, String> said = new LinkedHashMap<>();
            names.forEach((full, constant) -> said.put(constant, JavaFrontend.types.isCastable(type, types.get(full))
                    ? in.expr("\"Bool\"", null, Json.node("Is", "e", in.expr(of, null, Json.tuple("Local", "\"value\"")), "class", in.type(types.get(full))))
                    : in.expr("\"Bool\"", null, Json.tuple("Bool", "false"))));
            methods.add(chosen(in, self, "isInstance", name + "/1", List.of(Json.object("name", "\"value\"", "ty", of)), "\"Bool\"", said));
        });
        sorted.forEach((name, type) -> {
            String of = in.type(type);
            List<ClassSymbol> classes = objects(type);
            String value = classes.isEmpty() ? in.expr(TYPE, null, "\"Null\"") : constant(in, classes.getLast().type, null);
            for (int i = classes.size() - 2; i >= 0; i--) {
                Type one = classes.get(i).type;
                String is = in.expr("\"Bool\"", null, Json.node("Is", "e", in.expr(of, null, Json.tuple("Local", "\"value\"")), "class", in.type(one)));
                value = in.expr(TYPE, null, Json.node("Cond", "c", is, "t", constant(in, one, null), "e", value));
            }
            methods.add(in.method(name + "/1", "of", "Static", List.of(Json.object("name", "\"value\"", "ty", of)), TYPE,
                    List.of(in.stmt(null, Json.tuple("Return", value))), List.of(), 0));
        });
        List<String> constants = names.values().stream().map(n -> Json.object("name", Json.string(n), "class", "null", "ctor", "\"<init>/0\"",
                "args", "[]")).toList();
        output.add(Json.object("name", Json.string(NAME), "short", "\"Class\"", "kind", "\"Enum\"", "params", "[]", "abstract", "false", "supers",
                "[]", "fields", "[]", "methods", Json.list(methods), "constants", Json.list(constants), "file", "\"\""));
    }

    /** What Java calls the class: {@code [I} for an array of numbers. */
    private static String binary(Type type) {
        return type instanceof ArrayType a ? "[" + (a.elemtype.isPrimitive() ? String.valueOf("ZCBSIJFD".charAt(PRIMITIVES.indexOf(a.elemtype.getTag())))
                : a.elemtype instanceof ArrayType b ? binary(b) : "L" + binary(a.elemtype) + ";")
                : type.isPrimitive() ? type.toString() : type.tsym.flatName().toString();
    }

    /** A method that says something else for each constant. */
    private String chosen(ClassLowering in, String self, String shortName, String name, List<String> params, String result, Map<String, String> said) {
        List<String> arms = new ArrayList<>();
        said.forEach((constant, value) -> arms.add(Json.object("pats", Json.list(List.of(Json.tuple("Const",
                in.expr(TYPE, null, Json.node("Enum", "class", Json.string(NAME), "name", Json.string(constant)))))), "guard", "null", "body",
                Json.list(List.of(in.stmt(null, Json.tuple("Yield", value)))))));
        String match = in.expr(result, null, Json.node("Match", "subject", self, "arms", Json.list(arms)));
        return in.method(name, shortName, "Instance", params, result, List.of(in.stmt(null, Json.tuple("Return", match))), List.of(), 0);
    }
}
