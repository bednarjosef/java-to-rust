import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.function.Consumer;
import java.util.function.IntBinaryOperator;
import java.util.function.IntUnaryOperator;
import java.util.function.Predicate;
import java.util.function.Supplier;
import java.util.function.ToIntFunction;

public class FunctionsOfItsOwn {
    @FunctionalInterface
    interface Op {
        int apply(int a, int b);
    }

    interface Check<T> {
        boolean passes(T t);
    }

    interface Job {
        void run() throws Exception;
    }

    /** One that is kept in a list: it stays a kind of object. */
    interface Rule {
        String on(String text);
    }

    private final List<Rule> rules = new ArrayList<>();
    private int total;

    static int fold(int[] all, int start, Op op) {
        int out = start;
        for (int a : all) {
            out = op.apply(out, a);
        }
        return out;
    }

    static <T> List<T> chosen(List<T> all, Check<T> check) {
        List<T> out = new ArrayList<>();
        for (T t : all) {
            if (check.passes(t)) {
                out.add(t);
            }
        }
        return out;
    }

    static String attempt(String name, Job job) {
        try {
            job.run();
            return name + " is done";
        } catch (IllegalArgumentException e) {
            return name + ": " + e.getMessage();
        } catch (Exception e) {
            return name + " fails: " + e.getMessage();
        }
    }

    static int half(int n) {
        if (n % 2 != 0) {
            throw new IllegalArgumentException(n + " is odd");
        }
        return n / 2;
    }

    String add(int n) {
        return attempt("add", () -> {
            total += half(n);
        });
    }

    void rule(Rule rule) {
        rules.add(rule);
    }

    String ruled(String text) {
        for (Rule rule : rules) {
            text = rule.on(text);
        }
        return text;
    }

    int tally(List<Integer> all) {
        Consumer<Integer> add = n -> total += n;
        all.forEach(add);
        add.accept(100);
        return total;
    }

    static Supplier<Integer> later(IntUnaryOperator f, int n) {
        return () -> f.applyAsInt(n);
    }

    public static void main(String[] args) {
        int[] all = {1, 2, 3, 4};
        System.out.println(fold(all, 0, (a, b) -> a + b) + " " + fold(all, 1, (a, b) -> a * b) + " "
                + fold(all, 0, Math::max));
        List<String> texts = List.of("a", "abc", "a-b", "abcd");
        int least = 2;
        Check<String> longer = s -> s.length() > least;
        System.out.println(chosen(texts, longer) + " " + chosen(texts, s -> !s.contains("-")) + " "
                + chosen(List.of(1, 2, 3), n -> n > 1) + " " + longer.passes("ab"));

        System.out.println(attempt("four", () -> half(4)));
        System.out.println(attempt("five", () -> half(5)));
        System.out.println(attempt("six", () -> {
            throw new Exception("there is no six");
        }));
        int[] seen = new int[2];
        System.out.println(attempt("seven", () -> {
            seen[0]++;
            seen[1] = half(7);
        }));
        System.out.println(seen[0] + " " + seen[1]);
        FunctionsOfItsOwn own = new FunctionsOfItsOwn();
        System.out.println(own.add(4) + ", " + own.add(3) + ", " + own.add(10) + ", " + own.total);
        System.out.println(own.tally(List.of(1, 2, 3)));

        own.rule(s -> s + "!");
        own.rule(String::toUpperCase);
        System.out.println(own.ruled("rules"));

        IntBinaryOperator divisor = (a, b) -> {
            while (b != 0) {
                int rest = a % b;
                a = b;
                b = rest;
            }
            return a;
        };
        System.out.println(divisor.applyAsInt(12, 18) + " " + divisor.applyAsInt(7, 3));
        int[] count = {0};
        Runnable tick = () -> count[0]++;
        tick.run();
        tick.run();
        System.out.println(count[0]);
        Predicate<String> isLong = s -> s.length() > 3;
        System.out.println(texts.stream().filter(isLong).count() + " " + isLong.test("xyz") + " "
                + texts.stream().filter(isLong.negate()).toList());
        IntUnaryOperator twice = n -> n * 2;
        System.out.println(later(twice, 21).get() + " " + twice.applyAsInt(4));

        Map<String, Integer> prices = new HashMap<>();
        prices.put("tea", 3);
        ToIntFunction<String> price = k -> prices.getOrDefault(k, 0);
        System.out.println(price.applyAsInt("tea") + price.applyAsInt("milk"));
        prices.put("milk", 4);
        System.out.println(price.applyAsInt("milk"));
        List<Integer> out = new ArrayList<>();
        Consumer<Integer> put = out::add;
        List.of(3, 4).forEach(put);
        put.accept(5);
        System.out.println(out);
    }
}
