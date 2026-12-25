import java.util.*;
import java.util.function.*;

/** Functions that are kept in maps, lists, fields and enums, with and without something of their own. */
public class KeptFunctions {
    interface Rule { boolean holds(int n, String s); }
    enum Op { PLUS("+", (a, b) -> a + b), MINUS("-", (a, b) -> a - b), POWER("^", (a, b) -> { int r = 1; for (int i = 0; i < b; i++) r *= a; return r; });
        final String sign; private final IntBinaryOperator f;
        Op(String sign, IntBinaryOperator f) { this.sign = sign; this.f = f; }
        int apply(int a, int b) { return f.applyAsInt(a, b); } }
    record Command(String name, String help, Consumer<List<String>> run) {}
    static final Map<String, Function<Double, Double>> UNITS = new TreeMap<>();
    static { UNITS.put("km", x -> x * 1000); UNITS.put("cm", x -> x / 100); UNITS.put("m", Function.identity()); }
    static final List<Supplier<String>> TEXTS = List.of(() -> "one", () -> "two".toUpperCase());
    private final List<Rule> rules = new ArrayList<>();
    void rule(Rule r) { rules.add(r); }
    boolean all(int n, String s) { for (Rule r : rules) if (!r.holds(n, s)) return false; return true; }
    static IntUnaryOperator pick(boolean twice) { return twice ? x -> x * 2 : x -> x * x; }
    static <A, B, C> Function<A, Function<B, C>> curried(BiFunction<A, B, C> f) { return a -> b -> f.apply(a, b); }
    public static void main(String[] args) {
        Map<String, BinaryOperator<Integer>> ops = new TreeMap<>();
        ops.put("+", Integer::sum); ops.put("-", (a, b) -> a - b); ops.put("max", Math::max);
        ops.forEach((k, f) -> System.out.print(k + "=" + f.apply(9, 4) + " "));
        System.out.println(ops.get("-").apply(3, 5));
        List<Function<Integer, Integer>> steps = List.of(x -> x + 1, x -> x * 10, x -> x - 3);
        int n = 4; for (Function<Integer, Integer> s : steps) n = s.apply(n);
        System.out.println(n);
        for (Op o : Op.values()) System.out.print(o + " 7 " + o.sign + " 2 = " + o.apply(7, 2) + "; ");
        System.out.println();
        for (Map.Entry<String, Function<Double, Double>> e : UNITS.entrySet()) System.out.println(e.getKey() + " " + e.getValue().apply(12.5));
        for (Supplier<String> t : TEXTS) System.out.print(t.get() + " ");
        KeptFunctions f = new KeptFunctions(); f.rule((k, s) -> k > 2); f.rule((k, s) -> s.length() == k);
        System.out.println(f.all(3, "abc") + " " + f.all(2, "ab") + " " + pick(true).applyAsInt(5) + " " + pick(false).applyAsInt(5));
        Command[] commands = {new Command("sum", "adds", l -> System.out.println(l.size())), new Command("list", "shows", l -> l.forEach(System.out::println))};
        for (Command c : commands) { System.out.print(c.name() + ": " + c.help() + " -> "); c.run().accept(List.of("a", "b")); }
        Predicate<String>[] tests = new Predicate[] {(Predicate<String>) s -> s.isEmpty(), (Predicate<String>) s -> s.startsWith("a")};
        System.out.println(tests[1].test("abc") + " " + tests[0].test("x"));
        Function<Integer, Integer> chosen = ops.containsKey("*") ? steps.get(0) : steps.get(1); System.out.println(chosen.apply(6));
        Function<Integer, Function<Integer, Integer>> plus = curried((a, b) -> a + b); System.out.println(plus.apply(3).apply(4));
        System.out.println(steps.stream().reduce(Function.identity(), Function::andThen).apply(1));
        Map<Character, Runnable> keys = Map.of('q', () -> System.out.println("quit")); Runnable r = keys.get('q'); if (r != null) r.run(); System.out.println(keys.get('z') == null);
    }
}
