import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.TreeMap;

/** Tables that are worked out once, for statics, and only read from then on; and one that is not. */
public class TablesAtStart {
    static final class Range {
        final int low;
        final int high;
        final String name;

        Range(int low, int high, String name) {
            this.low = low;
            this.high = high;
            this.name = name;
        }

        boolean has(int n) {
            return n >= low && n < high;
        }
    }

    private static final Range WHOLE = new Range(0, 64, "whole");
    private static final int[] SQUARES = squares(20);
    private static final long[][] WAYS = ways(8);
    private static final Map<String, Integer> PLACES = places(List.of("north", "east", "south", "west"));
    private static final List<Range> RANGES = ranges();
    private static final TreeMap<Integer, String> NAMES = names();
    private static final int EAST = PLACES.get("east");
    private static final String TITLE = String.join("+", PLACES.size() + "", NAMES.firstEntry().getValue());
    private static final Map<String, Integer> SEEN = new HashMap<>();

    private static int[] squares(int n) {
        int[] all = new int[n];
        for (int i = 0; i < n; i++) {
            all[i] = i * i;
        }
        return all;
    }

    private static long[][] ways(int n) {
        long[][] all = new long[n][n];
        for (int i = 0; i < n; i++) {
            for (int j = 0; j < n; j++) {
                all[i][j] = i == 0 || j == 0 ? 1 : all[i - 1][j] + all[i][j - 1];
            }
        }
        return all;
    }

    private static Map<String, Integer> places(List<String> names) {
        Map<String, Integer> all = new HashMap<>();
        for (String name : names) {
            all.put(name, all.size() * 10);
        }
        return all;
    }

    private static List<Range> ranges() {
        List<Range> all = new ArrayList<>();
        for (int i = 0; i < 4; i++) {
            all.add(new Range(i * 16, i * 16 + 16, "part" + i));
        }
        return all;
    }

    private static TreeMap<Integer, String> names() {
        TreeMap<Integer, String> all = new TreeMap<>();
        for (Map.Entry<String, Integer> e : PLACES.entrySet()) {
            all.put(e.getValue(), e.getKey());
        }
        return all;
    }

    static Range rangeOf(int n) {
        for (Range range : RANGES) {
            if (range.has(n)) {
                return range;
            }
        }
        return WHOLE;
    }

    static int count(String word) {
        return SEEN.merge(word, 1, Integer::sum);
    }

    static int sum(int[] numbers) {
        int sum = 0;
        for (int n : numbers) {
            sum += n;
        }
        return sum;
    }

    public static void main(String[] args) {
        System.out.println(TITLE + " " + EAST);
        for (int n = 5; n < 80; n += 13) {
            Range range = rangeOf(n);
            System.out.println(n + " is in " + range.name + ", " + (range.high - n) + " left, seen " + count(range.name));
        }
        System.out.println(sum(SQUARES) + " " + SQUARES[7] + " " + WAYS[7][7]);
        for (String place : new String[] {"west", "up"}) {
            Integer at = PLACES.get(place);
            System.out.println(place + " " + (at == null ? "nowhere" : NAMES.get(at) + at));
        }
        int[] own = SQUARES.clone();
        own[0] = 100;
        System.out.println(sum(own) + " " + SEEN.size());
    }
}
