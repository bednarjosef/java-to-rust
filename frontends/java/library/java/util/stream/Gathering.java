package library.java.util.stream;

import java.util.List;
import java.util.function.BiConsumer;
import java.util.function.Function;
import java.util.function.Supplier;
import java.util.stream.Collector;
import java.util.stream.Collectors;

/** Collectors that a program puts together itself. */
public final class Gathering {
    private Gathering() {}

    @SuppressWarnings("unchecked")
    public static <T, A, R> Collector<T, A, R> gathered(Supplier<A> made, BiConsumer<A, T> add, Function<A, R> done) {
        return (Collector<T, A, R>) (Collector<T, ?, R>) Collectors.collectingAndThen(Collectors.toList(), (List<T> of) -> {
            A all = made.get();
            for (T t : of) {
                add.accept(all, t);
            }
            return done.apply(all);
        });
    }

    /** One that is a class of the program. */
    public static <T, A, R> Collector<T, A, R> gathered(OwnCollector<T, A, R> own) {
        return gathered(own.supplier(), own.accumulator(), own.finisher());
    }

    @SuppressWarnings("unchecked")
    public static <T, A> Collector<T, A, A> gathered(Supplier<A> made, BiConsumer<A, T> add) {
        return (Collector<T, A, A>) (Collector<T, ?, A>) Collectors.collectingAndThen(Collectors.toList(), (List<T> of) -> {
            A all = made.get();
            for (T t : of) {
                add.accept(all, t);
            }
            return all;
        });
    }
}
