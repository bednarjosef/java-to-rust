import java.util.*;
import java.util.function.*;
import java.util.stream.*;

/** Collectors that are classes of the program. */
public class OwnGatherers {
    static final class Simple<T, A, R> implements Collector<T, A, R> {
        private final Supplier<A> supplier;
        private final BiConsumer<A, T> accumulator;
        private final BinaryOperator<A> combiner;
        private final Function<A, R> finisher;
        private final Set<Characteristics> characteristics;

        Simple(Supplier<A> supplier, BiConsumer<A, T> accumulator, BinaryOperator<A> combiner, Function<A, R> finisher,
                Set<Characteristics> characteristics) {
            this.supplier = supplier;
            this.accumulator = accumulator;
            this.combiner = combiner;
            this.finisher = finisher;
            this.characteristics = characteristics;
        }

        @Override
        public Supplier<A> supplier() { return supplier; }

        @Override
        public BiConsumer<A, T> accumulator() { return accumulator; }

        @Override
        public BinaryOperator<A> combiner() { return combiner; }

        @Override
        public Function<A, R> finisher() { return finisher; }

        @Override
        public Set<Characteristics> characteristics() { return characteristics; }
    }

    /** The range of the numbers. */
    static class Range implements Collector<Integer, int[], String> {
        @Override
        public Supplier<int[]> supplier() { return () -> new int[] {Integer.MAX_VALUE, Integer.MIN_VALUE}; }

        @Override
        public BiConsumer<int[], Integer> accumulator() {
            return (range, n) -> {
                range[0] = Math.min(range[0], n);
                range[1] = Math.max(range[1], n);
            };
        }

        @Override
        public BinaryOperator<int[]> combiner() {
            return (a, b) -> new int[] {Math.min(a[0], b[0]), Math.max(a[1], b[1])};
        }

        @Override
        public Function<int[], String> finisher() { return range -> range[0] + " to " + range[1]; }

        @Override
        public Set<Characteristics> characteristics() { return Set.of(Characteristics.UNORDERED); }
    }

    static Collector<Object, ?, String> joining(String delimiter, String before, String after, Function<Object, String> text) {
        return new Simple<>(() -> new StringJoiner(delimiter, before, after), (all, x) -> all.add(text.apply(x)), StringJoiner::merge,
                StringJoiner::toString, Collections.emptySet());
    }

    static String join(List<?> all, String separator) {
        return all.stream().collect(joining(separator, "<", ">", x -> x == null ? "-" : x.toString()));
    }

    public static void main(String[] args) {
        System.out.println(join(Arrays.asList("one", null, "three"), " | "));
        System.out.println(Stream.of(4, 8, 1, 7).collect(new Range()));
        System.out.println(join(List.of("alone"), ", "));
    }
}
