import java.util.ArrayList;
import java.util.HashMap;
import java.util.HashSet;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;

/** Records with an equals of their own beside others that are compared by their parts. */
public class RecordsThatSayEqual {
    record Spot(int x, int y, String note) {
        @Override
        public boolean equals(Object o) {
            return o instanceof Spot s && s.x == x && s.y == y;
        }

        @Override
        public int hashCode() {
            return 31 * x + y;
        }
    }

    record Way(Spot from, Spot to) {}

    sealed interface Mark permits Named, Placed, Both {}

    record Named(String name, int seen) implements Mark {
        @Override
        public boolean equals(Object o) {
            return o instanceof Named n && n.name.equals(name);
        }

        @Override
        public int hashCode() {
            return name.hashCode();
        }
    }

    record Placed(Spot at) implements Mark {}

    record Both(Mark first, Mark second) implements Mark {}

    public static void main(String[] args) {
        List<Spot> all = List.of(new Spot(1, 2, "a"), new Spot(2, 1, "b"));
        Set<Spot> set = new HashSet<>(all);
        System.out.println(all.contains(new Spot(2, 1, "c")) + " " + set.add(new Spot(1, 2, "d")) + " " + all.get(0).note() + set.size());
        Way there = new Way(all.get(0), all.get(1));
        System.out.println(there.equals(new Way(new Spot(1, 2, "x"), new Spot(2, 1, "y"))) + " " + there.equals(new Way(there.to(), there.from())));

        List<Mark> marks = new ArrayList<>();
        marks.add(new Named("one", 1));
        marks.add(new Placed(new Spot(5, 5, "five")));
        marks.add(new Both(marks.get(0), marks.get(1)));
        marks.add(new Both(new Named("one", 9), new Placed(new Spot(5, 5, "else"))));
        marks.add(new Both(marks.get(1), marks.get(0)));
        marks.add(new Named("one", 2));
        Map<Mark, Integer> counts = new HashMap<>();
        for (Mark m : marks) {
            counts.merge(m, 1, Integer::sum);
        }
        System.out.println(counts.size() + " " + counts.get(new Named("one", 0)) + " " + counts.get(marks.get(2)) + " "
                + counts.get(new Placed(new Spot(5, 5, ""))) + " " + marks.indexOf(marks.get(4)) + " " + marks.indexOf(marks.get(5)));
        System.out.println(new LinkedHashSet<>(marks).size() + " " + marks.get(0).equals(marks.get(1)));
    }
}
