import java.util.ArrayList;
import java.util.Collection;
import java.util.Collections;
import java.util.EnumMap;
import java.util.LinkedHashMap;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;

public class KindsOfPaths {
    enum Kind {
        BOUND, STUCK
    }

    static abstract class Node<D, N extends Node<D, N>> {
        final D data;

        Node(D data) {
            this.data = data;
        }

        abstract Kind[] kinds();

        abstract Collection<? extends N> byKind(Kind kind);

        abstract Iterable<? extends N> all();
    }

    static class Bound extends Node<String, Bound> {
        Set<Bound> deps = new LinkedHashSet<>();

        Bound(String name) {
            super(name);
        }

        Kind[] kinds() {
            return new Kind[] {Kind.BOUND};
        }

        Collection<? extends Bound> byKind(Kind kind) {
            if (kind == Kind.BOUND) {
                return deps;
            } else {
                throw new IllegalStateException();
            }
        }

        Iterable<? extends Bound> all() {
            return deps;
        }

        void merge(List<? extends Bound> nodes) {
            for (Bound n : nodes) {
                add(n.deps);
            }
            Set<Bound> next = new LinkedHashSet<>();
            for (Bound d : deps) {
                if (d != this) {
                    next.add(d);
                }
            }
            deps = next;
        }

        void add(Set<Bound> more) {
            for (Bound n : more) {
                deps.add(n);
            }
        }
    }

    static class Cause extends Node<Integer, Cause> {
        final Map<Kind, List<Cause>> byKind = new EnumMap<>(Kind.class);

        Cause(int number) {
            super(number);
            for (Kind k : kinds()) {
                byKind.put(k, new ArrayList<>());
            }
        }

        Kind[] kinds() {
            return Kind.values();
        }

        Collection<? extends Cause> byKind(Kind kind) {
            return byKind.get(kind);
        }

        Iterable<? extends Cause> all() {
            List<Cause> out = new ArrayList<>();
            for (List<Cause> l : byKind.values()) {
                out.addAll(l);
            }
            return out;
        }
    }

    static class Walk<D, N extends Node<D, N>> {
        final StringBuilder out = new StringBuilder();

        void go(N from, int depth) {
            for (Kind k : from.kinds()) {
                for (N to : new ArrayList<>(from.byKind(k))) {
                    out.append(from.data).append(depth).append(to.data).append(' ');
                    if (depth < 3) {
                        go(to, depth + 1);
                    }
                }
            }
        }

        int count(N from) {
            int n = 0;
            for (N to : from.all()) {
                n++;
            }
            return n;
        }
    }

    static abstract class Place {
        abstract Collection<String> paths();

        boolean has(String name) {
            return KindsOfPaths.has(paths(), name);
        }
    }

    static class Output extends Place {
        String dir;

        Collection<String> paths() {
            return dir == null ? null : Collections.singleton(dir);
        }
    }

    static class Search extends Place {
        Collection<String> found;

        void set(Iterable<String> all) {
            List<String> out = new ArrayList<>();
            for (String s : all) {
                out.add(s + "/");
            }
            found = out;
        }

        Collection<String> paths() {
            return found == null ? null : Collections.unmodifiableCollection(found);
        }
    }

    static class Table extends Place {
        final Map<String, Integer> names = new LinkedHashMap<>();

        Collection<String> paths() {
            return Collections.unmodifiableCollection(names.keySet());
        }

        boolean knows(String name) {
            return KindsOfPaths.has(names.keySet(), name);
        }
    }

    static boolean has(Collection<String> all, String name) {
        if (all == null) {
            return false;
        }
        for (String s : all) {
            if (name.startsWith(s)) {
                return true;
            }
        }
        return false;
    }

    public static void main(String[] args) {
        Bound a = new Bound("a");
        Bound b = new Bound("b");
        Bound c = new Bound("c");
        a.deps.add(b);
        b.deps.add(c);
        c.deps.add(a);
        Walk<String, Bound> names = new Walk<>();
        names.go(a, 0);
        a.merge(List.of(b, c));
        System.out.println(names.out + "" + names.count(a));
        Cause one = new Cause(1);
        Cause two = new Cause(2);
        one.byKind.get(Kind.STUCK).add(two);
        one.byKind.get(Kind.BOUND).add(two);
        two.byKind.get(Kind.STUCK).add(two);
        Walk<Integer, Cause> numbers = new Walk<>();
        numbers.go(one, 0);
        System.out.println(numbers.out + "" + numbers.count(one));

        Output output = new Output();
        Search search = new Search();
        Table table = new Table();
        table.names.put("lib", 3);
        table.names.put("src", 4);
        Place[] places = {output, search, table};
        for (Place p : places) {
            System.out.print(p.has("lib/x") + " ");
        }
        output.dir = "out";
        search.set(List.of("lib", "bin"));
        for (Place p : places) {
            System.out.print(p.has("lib/x") + (p.paths().size() + " "));
        }
        System.out.println(table.knows("srcs") + " " + table.knows("out"));
    }
}
