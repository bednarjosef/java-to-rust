import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collection;
import java.util.Collections;
import java.util.HashMap;
import java.util.HashSet;
import java.util.LinkedHashMap;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Map;
import java.util.Objects;
import java.util.Set;
import java.util.stream.Collectors;

/** What is done with sets whose elements several places share and that say themselves what is equal. */
public class SetsOfSetsShared {
    static final class Kind {
        final String name;
        final List<Kind> parts = new ArrayList<>();
        int seen;

        Kind(String name) {
            this.name = name;
        }

        @Override
        public boolean equals(Object other) {
            return other instanceof Kind kind && name.equals(kind.name) && parts.size() == kind.parts.size();
        }

        @Override
        public int hashCode() {
            return name.hashCode() + parts.size();
        }

        @Override
        public String toString() {
            return name;
        }
    }

    interface Shape {
        Kind kind();
    }

    static final class Plain implements Shape {
        private final Kind kind;

        Plain(Kind kind) {
            this.kind = kind;
        }

        @Override
        public Kind kind() {
            return kind;
        }

        @Override
        public boolean equals(Object other) {
            return other instanceof Plain plain && plain.kind.equals(kind);
        }

        @Override
        public int hashCode() {
            return Objects.hash(kind);
        }
    }

    static final class Nested implements Shape {
        private final Kind kind;
        private final Shape[] shapes;

        Nested(Kind kind, Shape... shapes) {
            this.kind = kind;
            this.shapes = shapes;
        }

        @Override
        public Kind kind() {
            return kind;
        }

        @Override
        public boolean equals(Object other) {
            return other instanceof Nested nested && nested.kind.equals(kind)
                && Arrays.equals(shapes, nested.shapes);
        }

        @Override
        public int hashCode() {
            return 31 * kind.hashCode() + Arrays.hashCode(shapes);
        }
    }

    private final Set<Set<Shape>> tried = new HashSet<>();
    private final Map<Kind, Set<Kind>> uses = new LinkedHashMap<>();

    static Set<Shape> reduced(Set<Shape> shapes) {
        Set<Shape> current = new HashSet<>(shapes);
        Set<Shape> gone = new HashSet<>();
        for (Shape shape : shapes) {
            if (shape instanceof Nested nested && nested.shapes.length == 0) {
                gone.add(shape);
                current.add(new Plain(nested.kind));
            }
        }
        current.removeAll(gone);
        return current.equals(shapes) ? shapes : current;
    }

    int rounds(Set<Shape> shapes) {
        int n = 0;
        boolean again = true;
        while (again) {
            Set<Shape> next = reduced(shapes);
            again = !next.equals(shapes) || tried.add(next);
            shapes = next;
            n++;
        }
        return n * 100 + shapes.size();
    }

    void use(Kind from, Kind... to) {
        from.seen++;
        for (Kind kind : to) {
            kind.seen++;
            uses.computeIfAbsent(from, k -> new LinkedHashSet<>()).add(kind);
        }
    }

    static boolean apart(Collection<Kind> one, Collection<Kind> other) {
        return Collections.disjoint(one, other);
    }

    public static void main(String[] args) {
        Kind list = new Kind("List");
        Kind text = new Kind("Text");
        Kind sameText = new Kind("Text");
        Kind pair = new Kind("Pair");
        pair.parts.add(list);
        pair.parts.add(text);
        SetsOfSetsShared all = new SetsOfSetsShared();
        Set<Shape> shapes = new HashSet<>(List.of(new Nested(text), new Plain(list),
            new Nested(pair, new Plain(list), new Nested(text)), new Nested(sameText, new Plain(text))));
        System.out.println(all.rounds(shapes) + " " + all.rounds(shapes) + " " + all.tried.size());

        all.use(list, text, pair, sameText);
        all.use(text, list);
        all.use(sameText, pair, text);
        for (Map.Entry<Kind, Set<Kind>> use : all.uses.entrySet()) {
            System.out.println(use.getKey() + " uses " + use.getValue());
        }
        System.out.println(list.seen + " " + text.seen + " " + sameText.seen + " " + pair.seen);
        List<Kind> two = new ArrayList<>(List.of(list, sameText));
        System.out.println(apart(two, List.of(pair)) + " " + apart(two, all.uses.get(text)));
        System.out.println(all.uses.get(list).containsAll(List.of(sameText, pair)) + " "
            + all.uses.get(list).containsAll(two));

        Map<String, Set<Kind>> byFirst = List.of(list, text, pair, sameText).stream()
            .collect(Collectors.groupingBy(k -> k.name.substring(1, 2), LinkedHashMap::new,
                Collectors.toCollection(LinkedHashSet::new)));
        System.out.println(byFirst);
        Map<Kind, List<Integer>> places = new HashMap<>();
        List<Kind> row = List.of(text, list, sameText, pair, list);
        for (int i = 0; i < row.size(); i++) {
            places.computeIfAbsent(row.get(i), k -> new ArrayList<>()).add(i);
        }
        System.out.println(places.get(text) + " " + places.get(list) + " " + places.getOrDefault(pair, List.of()));
        Set<Kind> kept = new LinkedHashSet<>(row);
        kept.retainAll(two);
        System.out.println(kept + " " + kept.equals(new HashSet<>(two)) + " " + kept.equals(Set.of(pair, list)));
        pair.parts.clear();
        System.out.println(kept.contains(pair) + " " + row.stream().distinct().count());
    }
}
