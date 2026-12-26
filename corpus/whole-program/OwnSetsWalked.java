import java.util.ArrayList;
import java.util.Collection;
import java.util.Comparator;
import java.util.HashSet;
import java.util.Iterator;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.TreeSet;

public class OwnSetsWalked {
    static class Refs<T extends Comparable<T>> extends HashSet<T> {
        Refs() {}

        Refs(Collection<T> all) {
            super(all);
        }

        T least() {
            T best = null;
            for (T t : this) {
                if (best == null || t.compareTo(best) < 0) {
                    best = t;
                }
            }
            return best;
        }
    }

    static class Path extends LinkedHashSet<String> {
        int added;

        Path with(String... parts) {
            for (String p : parts) {
                if (add(p)) {
                    added++;
                }
            }
            return this;
        }
    }

    static class Steps implements Iterable<Integer> {
        final int to;

        Steps(int to) {
            this.to = to;
        }

        public Iterator<Integer> iterator() {
            return new Iterator<Integer>() {
                int at;

                public boolean hasNext() {
                    return at < to;
                }

                public Integer next() {
                    return at++ * 2;
                }
            };
        }
    }

    static <T> String shown(Iterable<T> all) {
        StringBuilder out = new StringBuilder();
        Iterator<T> it = all.iterator();
        while (it.hasNext()) {
            out.append(it.next()).append(it.hasNext() ? "," : ".");
        }
        return out.toString();
    }

    public static void main(String[] args) {
        Refs<Integer> numbers = new Refs<>(List.of(7, 3, 9, 5));
        System.out.println(numbers.least() + " " + numbers.size() + " " + numbers.contains(9));
        System.out.println(new TreeSet<>(numbers));
        Refs<String> names = new Refs<>();
        names.add("b");
        names.add("a");
        System.out.println(names.least());
        Path path = new Path().with("lib", "bin", "lib");
        System.out.println(shown(path) + path.added + " " + shown(new Steps(4)));
        List<String> sorted = new ArrayList<>(path);
        sorted.sort(Comparator.reverseOrder());
        System.out.println(shown(sorted) + shown(path));
    }
}
