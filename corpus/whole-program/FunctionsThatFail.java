import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.function.BiFunction;
import java.util.function.Function;
import java.util.function.IntBinaryOperator;
import java.util.function.Supplier;

public class FunctionsThatFail {
    static class Limit extends RuntimeException {
        final int most;

        Limit(int most) {
            super("more than " + most);
            this.most = most;
        }
    }

    interface Step {
        void run(int n);
    }

    private final Map<String, BiFunction<Integer, Integer, Integer>> known = new HashMap<>();
    private final List<Runnable> later = new ArrayList<>();
    private int total;

    FunctionsThatFail() {
        known.put("+", (a, b) -> a + b);
        known.put("/", (a, b) -> {
            if (b == 0) {
                throw new IllegalArgumentException(a + " by nothing");
            }
            return a / b;
        });
    }

    int work(String name, int a, int b) {
        BiFunction<Integer, Integer, Integer> f = known.get(name);
        if (f == null) {
            throw new IllegalStateException("no " + name);
        }
        return f.apply(a, b);
    }

    String shown(String name, int a, int b) {
        try {
            return name + " is " + work(name, a, b);
        } catch (IllegalArgumentException | IllegalStateException e) {
            return name + " fails: " + e.getMessage();
        }
    }

    void plan(int n, int most) {
        later.add(() -> {
            if (total + n > most) {
                throw new Limit(most);
            }
            total += n;
        });
    }

    int runAll() {
        int failed = 0;
        for (Runnable r : later) {
            try {
                r.run();
            } catch (Limit e) {
                failed += e.most;
            } finally {
                total++;
            }
        }
        return failed;
    }

    static int checked(int n) {
        if (n % 2 != 0) {
            throw new IllegalArgumentException("odd " + n);
        }
        return n / 2;
    }

    static <T> T orElse(Supplier<T> first, T other) {
        try {
            return first.get();
        } catch (RuntimeException e) {
            return other;
        }
    }

    static int twice(Function<Integer, Integer> f, int n) {
        return f.apply(f.apply(n));
    }

    static int each(int[] all, IntBinaryOperator op) {
        int out = 0;
        for (int a : all) {
            out = op.applyAsInt(out, a);
        }
        return out;
    }

    static String guarded(Runnable r) {
        try {
            r.run();
            return "fine";
        } catch (Limit e) {
            return "limit " + e.most;
        } catch (IllegalArgumentException e) {
            return e.getMessage();
        }
    }

    public static void main(String[] args) {
        FunctionsThatFail f = new FunctionsThatFail();
        System.out.println(f.shown("+", 3, 4) + ", " + f.shown("/", 9, 3));
        System.out.println(f.shown("/", 9, 0) + ", " + f.shown("*", 1, 1));
        f.plan(5, 10);
        f.plan(4, 9);
        f.plan(3, 20);
        System.out.println(f.runAll() + " " + f.total);
        System.out.println(orElse(() -> checked(8), -1) + " " + orElse(() -> checked(7), -1));
        System.out.println(orElse(() -> "a" + checked(6), "b") + " " + orElse(() -> "a" + checked(5), "b"));
        try {
            System.out.println(twice(FunctionsThatFail::checked, 12));
            System.out.println(twice(n -> checked(n + 1), 12));
        } catch (IllegalArgumentException e) {
            System.out.println("not twice: " + e.getMessage());
        }
        int[] all = {4, 6, 8};
        System.out.println(each(all, (a, b) -> a + checked(b)) + " " + each(all, Math::max));
        Runnable inner = () -> {
            try {
                checked(3);
            } catch (IllegalArgumentException e) {
                System.out.println("inside: " + e.getMessage());
                throw new Limit(3);
            }
        };
        System.out.println(guarded(inner));
        for (int i = 2; i < 5; i++) {
            int n = i;
            System.out.println(guarded(() -> checked(n)));
        }
    }
}
