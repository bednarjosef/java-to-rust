import java.util.*;

/** Functions given to a map or a stream that fail or change the object that has the map. */
public class FailuresInFunctionValues {
    static final class Refused extends RuntimeException {
        Refused(String m) { super(m); }
    }
    static final class Table {
        private final Map<String, Integer> known = new HashMap<>();
        private int made;

        private int parse(String text) {
            made++;
            if (text.isEmpty() || !Character.isDigit(text.charAt(0))) throw new Refused("not a number: " + text);
            int n = 0;
            for (char c : text.toCharArray()) n = n * 10 + (c - '0');
            return n;
        }
        int of(String text) { return known.computeIfAbsent(text, this::parse); }
    }
    static boolean wanted(int n, int least) {
        if (n < 0) throw new Refused("below zero: " + n);
        return n >= least;
    }
    static long count(List<Integer> all, int least) {
        return all.stream().filter(n -> wanted(n, least)).count();
    }
    static List<Integer> parsed(Table t, List<String> texts) {
        return texts.stream().map(t::of).toList();
    }

    public static void main(String[] args) {
        Table t = new Table();
        System.out.println(t.of("12") + t.of("30") + t.of("12") + " made " + t.made);
        try {
            t.of("x1");
        } catch (Refused e) {
            System.out.println(e.getMessage());
        }
        System.out.println(t.known.size() + " " + count(List.of(1, 5, 9), 4));
        try {
            System.out.println(count(List.of(1, -5, 9), 4));
        } catch (Refused e) {
            System.out.println(e.getMessage());
        }
        System.out.println(parsed(t, List.of("4", "5")));
        try {
            System.out.println(parsed(t, List.of("4", "y")));
        } catch (Refused e) {
            System.out.println(e.getMessage());
        }
    }
}
