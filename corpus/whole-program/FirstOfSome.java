import java.util.*;

public class FirstOfSome {
    /** The numbers from one on that a rule lets through. */
    static class Counted implements Iterator<Integer> {
        private final int step, end;
        private int at;
        Counted(int step, int end) { this.step = step; this.end = end; }
        @Override public boolean hasNext() { return at + step <= end; }
        @Override public Integer next() { return at += step; }
    }

    record Steps(int step, int end) implements Iterable<Integer> {
        @Override public Iterator<Integer> iterator() { return new Counted(step, end); }
    }

    static String only(Set<String> names) {
        return switch (names.size()) {
            case 0 -> "none";
            case 1 -> names.iterator().next();
            default -> "one of " + names;
        };
    }

    static int sum(Iterator<Integer> all) {
        int sum = 0;
        while (all.hasNext()) sum += all.next();
        return sum;
    }

    public static void main(String[] args) {
        Map<String, Integer> ages = new LinkedHashMap<>();
        ages.put("Ada", 36);
        ages.put("Bob", 41);
        Set<String> names = new TreeSet<>(ages.keySet());
        System.out.println(only(names) + ", " + only(Set.of("Cy")) + ", " + only(Set.of()));
        System.out.println(ages.keySet().iterator().next() + " " + ages.values().iterator().next());
        Map.Entry<String, Integer> first = ages.entrySet().iterator().next();
        System.out.println(first.getKey() + "=" + first.getValue());
        System.out.println(new Steps(3, 10).iterator().next() + " " + sum(new Steps(3, 10).iterator()) + " " + sum(names.stream().map(String::length).toList().iterator()));
        var lengths = names.iterator();
        int all = 0;
        while (lengths.hasNext()) all += lengths.next().length();
        var steps = new Steps(2, 5).iterator();
        System.out.println(all + " " + steps.next() + steps.next() + steps.hasNext());
        List<Integer> numbers = new ArrayList<>(List.of(5, 6));
        if (numbers.iterator().hasNext()) System.out.println(numbers.iterator().next());
        numbers.clear();
        System.out.println(numbers.iterator().hasNext());
        try {
            System.out.println(numbers.iterator().next());
        } catch (NoSuchElementException e) {
            System.out.println("nothing there");
        }
    }
}
