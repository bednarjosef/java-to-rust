import java.util.ArrayList;
import java.util.List;
import java.util.function.BiConsumer;
import java.util.function.Supplier;
import java.util.function.Function;

/** Functions that change what they are given. */
public class FunctionsThatFill {
    static class Bag {
        private final List<Integer> parts = new ArrayList<>();
        void add(int part) { parts.add(part); }
        int sum() { int s = 0; for (int p : parts) s += p; return s; }
    }
    static int fold(Supplier<Bag> made, BiConsumer<Bag, Integer> add, Function<Bag, Integer> done, List<Integer> of) {
        Bag all = made.get();
        for (int t : of) add.accept(all, t);
        return done.apply(all);
    }
    static String text(BiConsumer<StringBuilder, Integer> add, List<Integer> of) {
        StringBuilder all = new StringBuilder();
        for (int t : of) add.accept(all, t);
        return all.toString();
    }
    public static void main(String[] args) {
        System.out.println(fold(Bag::new, Bag::add, Bag::sum, List.of(1, 2, 3)));
        System.out.println(fold(Bag::new, (b, n) -> b.add(n * n), Bag::sum, List.of(1, 2, 3)));
        System.out.println(text((b, n) -> b.append(n).append(';'), List.of(1, 2, 3)));
        System.out.println(text((b, n) -> b.append(n), List.of(1, 2, 3)));
    }
}
