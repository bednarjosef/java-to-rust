import java.util.ArrayList;
import java.util.HashMap;
import java.util.HashSet;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.Objects;
import java.util.Set;

/** Sets of pairs whose parts several places share, and that say themselves what is equal to them. */
public class PairsOfShared {
    static final class Pair<A, B> {
        final A first;
        final B second;

        Pair(A first, B second) {
            this.first = first;
            this.second = second;
        }

        static <A, B> Pair<A, B> of(A first, B second) {
            return new Pair<>(first, second);
        }

        @Override
        public boolean equals(Object other) {
            return other instanceof Pair<?, ?> pair
                && Objects.equals(first, pair.first)
                && Objects.equals(second, pair.second);
        }

        @Override
        public int hashCode() {
            return first.hashCode() * 31 + second.hashCode();
        }
    }

    static final class Source {
        final String path;
        final List<Source> includes = new ArrayList<>();
        int reads;

        Source(String path) {
            this.path = path;
        }

        @Override
        public boolean equals(Object other) {
            return other instanceof Source source && path.equals(source.path);
        }

        @Override
        public int hashCode() {
            return path.hashCode();
        }
    }

    static final class Log {
        private final Set<Pair<Source, Integer>> reported = new HashSet<>();
        private final Map<Pair<Source, Source>, Integer> steps = new HashMap<>();
        private final Map<Pair<String, Integer>, String> words = new LinkedHashMap<>();
        int dropped;

        boolean report(Source source, int at, String message) {
            source.reads++;
            if (!reported.add(new Pair<>(source, at))) {
                dropped++;
                return false;
            }
            words.putIfAbsent(Pair.of(message, at), source.path);
            System.out.println(source.path + ":" + at + ": " + message);
            return true;
        }

        void step(Source from, Source to) {
            steps.merge(Pair.of(from, to), 1, Integer::sum);
        }
    }

    public static void main(String[] args) {
        Source main = new Source("Main.java");
        Source again = new Source("Main.java");
        Source other = new Source("Other.java");
        main.includes.add(other);
        other.includes.add(main);
        Log log = new Log();
        log.report(main, 3, "missing return");
        log.report(again, 3, "missing return");
        log.report(other, 3, "missing return");
        log.report(main, 4, "unreachable");
        for (Source s : List.of(main, again, other)) {
            for (Source to : s.includes) {
                log.step(s, to);
                to.reads += 10;
            }
        }
        again.includes.add(other);
        log.step(again, other);
        System.out.println(log.dropped + " dropped, " + log.steps.get(Pair.of(main, other)) + " steps, "
            + log.steps.size() + " ways, " + log.steps.containsKey(Pair.of(other, other)));
        System.out.println(main.reads + " " + again.reads + " " + other.reads + " " + log.words.size());
    }
}
