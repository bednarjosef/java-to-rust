import java.util.*;
import java.util.function.*;

public class ObjectsAsFunctions {
    record P(String name, int age) {
    }

    static class ByAge implements Comparator<P> {
        private final boolean down;
        int calls;

        ByAge(boolean down) {
            this.down = down;
        }

        @Override
        public int compare(P a, P b) {
            calls++;
            return down ? b.age() - a.age() : a.age() - b.age();
        }
    }

    static class Longer implements Predicate<String> {
        private final int than;

        Longer(int than) {
            this.than = than;
        }

        @Override
        public boolean test(String s) {
            return s.length() > than;
        }
    }

    static class Count implements Runnable, Supplier<Integer> {
        private int n;

        @Override
        public void run() {
            n++;
        }

        @Override
        public Integer get() {
            return n;
        }
    }

    static void twice(Runnable r) {
        r.run();
        r.run();
    }

    enum Op implements IntBinaryOperator {
        PLUS {
            @Override
            public int applyAsInt(int a, int b) {
                return a + b;
            }
        },
        TIMES {
            @Override
            public int applyAsInt(int a, int b) {
                return a * b;
            }
        }
    }

    static int fold(int[] of, int from, IntBinaryOperator op) {
        for (int i : of) {
            from = op.applyAsInt(from, i);
        }
        return from;
    }

    static class Range implements Iterable<Integer> {
        private final int from, to;

        Range(int from, int to) {
            this.from = from;
            this.to = to;
        }

        @Override
        public Iterator<Integer> iterator() {
            return new Walk();
        }

        private class Walk implements Iterator<Integer> {
            private int at = from;

            @Override
            public boolean hasNext() {
                return at < to;
            }

            @Override
            public Integer next() {
                if (at >= to) {
                    throw new NoSuchElementException("past " + to);
                }
                return at++;
            }
        }
    }

    public static void main(String[] args) {
        List<P> all = new ArrayList<>(List.of(new P("a", 3), new P("b", 1), new P("c", 2)));
        all.sort(new ByAge(true));
        System.out.println(all);
        Collections.sort(all, new ByAge(false));
        System.out.println(all.get(0).name());
        List<String> words = new ArrayList<>(List.of("one", "three", "five"));
        words.removeIf(new Longer(3));
        System.out.println(words + " " + new Longer(1).negate().test("x"));
        Count c = new Count();
        twice(c);
        twice(c::run);
        System.out.println(c.get());
        System.out.println(fold(new int[] {2, 3, 4}, 1, Op.TIMES) + " " + fold(new int[] {2, 3, 4}, 0, Op.PLUS));
        int sum = 0;
        for (int i : new Range(3, 7)) {
            sum += i;
        }
        System.out.println(sum);
        try {
            Iterator<Integer> it = new Range(1, 1).iterator();
            it.next();
        } catch (NoSuchElementException e) {
            System.out.println(e.getMessage());
        }
        BiFunction<Integer, Integer, Integer> gcd = new BiFunction<>() {
            @Override
            public Integer apply(Integer a, Integer b) {
                return b == 0 ? a : apply(b, a % b);
            }
        };
        System.out.println(gcd.apply(84, 36));
        More.run();
    }
}

interface Rule extends Predicate<Integer> {
    default Rule not() {
        return n -> !test(n);
    }
}

abstract class Step implements Function<Integer, Integer> {
    int times;

    static Step add(int k) {
        return new Step() {
            @Override
            public Integer apply(Integer x) {
                times++;
                return x + k;
            }
        };
    }
}

enum Calc implements BinaryOperator<Integer> {
    MAX(Math::max), LAST((a, b) -> b);

    private final BinaryOperator<Integer> f;

    Calc(BinaryOperator<Integer> f) {
        this.f = f;
    }

    @Override
    public Integer apply(Integer a, Integer b) {
        return f.apply(a, b);
    }
}

class More {
    static void run() {
        Rule even = n -> n % 2 == 0;
        System.out.println(even.test(4) + " " + even.not().test(4) + " " + even.and(n -> n > 5).test(4));
        List<Integer> all = new ArrayList<>(List.of(1, 2, 3, 4, 5, 6));
        all.removeIf(even);
        System.out.println(all + " " + all.stream().filter(even.not()).count());
        Step three = Step.add(3);
        System.out.println(all.stream().map(three).toList() + " " + three.times);
        System.out.println(three.andThen(x -> x * 2).apply(1));
        System.out.println(all.stream().reduce(Calc.MAX).get() + " " + all.stream().reduce(0, Calc.LAST));
        Map<String, Integer> m = new TreeMap<>(Map.of("a", 5));
        m.merge("a", 3, Calc.MAX);
        System.out.println(m + " " + ObjectsAsFunctions.Op.TIMES.applyAsInt(6, 7));
        Comparator<String> by = new Comparator<>() {
            private int asked;

            @Override
            public int compare(String a, String b) {
                asked++;
                return tail(a).compareTo(tail(b));
            }

            private String tail(String s) {
                return s.substring(s.length() - 1);
            }

            @Override
            public String toString() {
                return "asked " + (asked > 0);
            }
        };
        List<String> words = new ArrayList<>(List.of("ab", "ca", "bc"));
        words.sort(by.reversed());
        System.out.println(words);
    }
}
