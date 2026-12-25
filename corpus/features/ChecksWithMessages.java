import java.util.HashMap;
import java.util.Map;
import java.util.function.IntUnaryOperator;
import java.util.function.Supplier;

/** Small functions that are given a function and run it at most once. */
public class ChecksWithMessages {
    static void check(boolean ok, Supplier<String> message) {
        if (!ok) {
            throw new IllegalStateException(message.get());
        }
    }

    static void ifPositive(int value, Runnable then) {
        if (value > 0) {
            then.run();
        }
    }

    static int twice(int value, IntUnaryOperator step) {
        return step.applyAsInt(step.applyAsInt(value));
    }

    static int count = 0;

    static int next() {
        System.out.println("next");
        return ++count;
    }

    static class Tables {
        private final Map<String, Integer> sizes = new HashMap<>();

        void add(String name, int size) {
            check(!sizes.containsKey(name), () -> "there is a table " + name + " of " + sizes.get(name));
            check(size >= 0, () -> "table " + name + " has " + size + " rows");
            sizes.put(name, size);
        }

        int size(String name) {
            Integer size = sizes.get(name);
            check(size != null, () -> "no table " + name);
            return size;
        }
    }

    public static void main(String[] args) {
        Tables tables = new Tables();
        tables.add("cards", 12);
        tables.add("buffs", 3);
        System.out.println(tables.size("cards") + tables.size("buffs"));
        check(next() == 1, () -> "count is " + count);
        ifPositive(next(), () -> System.out.println("positive " + count));
        ifPositive(-1, () -> System.out.println("not printed"));
        System.out.println(twice(5, x -> x * 3 + 1));
        String[] wrong = {"cards", "arenas", "spells"};
        for (int i = 0; i < wrong.length; i++) {
            String name = wrong[i];
            try {
                if (i == 1) {
                    tables.size(name);
                } else {
                    tables.add(name, -i);
                }
            } catch (IllegalStateException e) {
                System.out.println(e.getMessage());
            }
        }
        check(count == 3, () -> "at the end the count is " + count);
    }
}
