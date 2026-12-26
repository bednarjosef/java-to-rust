import java.util.*;

public class CopiedWhole {
    static class Plan {
        final String name;
        private final Set<String> places;
        private final TreeSet<Integer> days;
        private final Map<String, Integer> costs;
        private int changes;

        Plan(String name) {
            this(name, new LinkedHashSet<>(), new TreeSet<>(), new TreeMap<>());
        }

        private Plan(String name, Set<String> places, TreeSet<Integer> days, Map<String, Integer> costs) {
            this.name = name;
            this.places = places;
            this.days = days;
            this.costs = costs;
        }

        Plan copy() {
            Plan p = new Plan(name, new LinkedHashSet<>(places), new TreeSet<>(days), new TreeMap<>(costs));
            p.changes = changes;
            return p;
        }

        void visit(String place, int day, int cost) {
            places.add(place);
            days.add(day);
            costs.merge(place, cost, Integer::sum);
            changes++;
        }

        List<String> sorted() {
            return new ArrayList<>(new TreeSet<>(places));
        }

        @Override public String toString() {
            return name + places + days + costs + changes;
        }
    }

    static class Range implements Cloneable {
        int from;
        int to;
        String label;

        Range(int from, int to, String label) {
            this.from = from;
            this.to = to;
            this.label = label;
        }

        @Override public Range clone() {
            return new Range(from, to, label);
        }

        void widen() {
            from--;
            to++;
            label += "+";
        }
    }

    public static void main(String[] args) {
        Plan first = new Plan("south");
        first.visit("Rome", 3, 20);
        first.visit("Bari", 5, 7);
        Plan second = first.copy();
        second.visit("Rome", 9, 11);
        second.visit("Ostia", 1, 2);
        System.out.println(first + " " + second);
        System.out.println(second.sorted() + " " + first.sorted());

        Range small = new Range(3, 5, "r");
        Range wide = small.clone();
        wide.widen();
        wide.widen();
        System.out.println(small.from + ".." + small.to + small.label + " " + wide.from + ".." + wide.to + wide.label);
    }
}
