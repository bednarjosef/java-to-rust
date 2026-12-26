import java.util.*;

/** Positions that are kept in maps and in lists of lists, and looked up again. */
public class PlacesKeptInTables {
    private final List<String> names = new ArrayList<>();
    private final Map<String, Integer> places = new TreeMap<>();
    private final List<List<Integer>> next = new ArrayList<>();

    int placeOf(String name) {
        Integer known = places.get(name);
        if (known != null) {
            return known;
        }
        int at = names.size();
        names.add(name);
        places.put(name, at);
        next.add(new ArrayList<>());
        return at;
    }

    void join(String a, String b) {
        int from = placeOf(a);
        int to = placeOf(b);
        next.get(from).add(to);
        next.get(to).add(from);
    }

    String walk(String start) {
        StringBuilder out = new StringBuilder();
        boolean[] seen = new boolean[names.size()];
        Deque<Integer> open = new ArrayDeque<>();
        Integer first = places.get(start);
        if (first == null) {
            return "no " + start;
        }
        open.add(first);
        seen[first] = true;
        while (!open.isEmpty()) {
            int at = open.remove();
            out.append(names.get(at)).append(' ');
            for (int to : next.get(at)) {
                if (!seen[to]) {
                    seen[to] = true;
                    open.add(to);
                }
            }
        }
        return out.toString().trim();
    }

    /** Where a number is last, or -1: that is no position. */
    static String lasts(int[] of, int[] wanted) {
        Map<Integer, Integer> last = new HashMap<>();
        for (int i = 0; i < of.length; i++) {
            last.put(of[i], i);
        }
        StringBuilder out = new StringBuilder();
        for (int w : wanted) {
            int at = last.getOrDefault(w, -1);
            out.append(at).append(at >= 0 ? "=" + of[at] : "").append(' ');
        }
        return out.append(last.size()).toString();
    }

    static String pair(int[] of, int sum) {
        Map<Integer, Integer> seen = new HashMap<>();
        for (int i = 0; i < of.length; i++) {
            Integer other = seen.get(sum - of[i]);
            if (other != null) {
                return other + "," + i;
            }
            seen.put(of[i], i);
        }
        return "none";
    }

    static int widest(int[] line) {
        Map<Integer, Integer> gaps = new TreeMap<>();
        for (int width : line) {
            int end = 0;
            for (int i = 0; i < width; i++) {
                end++;
                gaps.put(end, gaps.getOrDefault(end, 0) + 1);
            }
        }
        int best = 0;
        for (Map.Entry<Integer, Integer> e : gaps.entrySet()) {
            if (e.getValue() > best) {
                best = e.getValue();
            }
        }
        for (int key : gaps.keySet()) {
            if (gaps.get(key) == best) {
                return key * 100 + best;
            }
        }
        return best;
    }

    public static void main(String[] args) {
        PlacesKeptInTables all = new PlacesKeptInTables();
        System.out.println(all.walk("a") + "; " + all.places.size());
        all.join("a", "b");
        all.join("c", "d");
        all.join("b", "e");
        all.join("e", "a");
        System.out.println(all.walk("a") + "; " + all.walk("d") + "; " + all.walk("z"));
        for (Map.Entry<String, Integer> e : all.places.entrySet()) {
            System.out.print(e.getKey() + "=" + e.getValue() + " " + all.next.get(e.getValue()).size() + ", ");
        }
        System.out.println();
        for (String name : all.places.keySet()) {
            System.out.print(all.names.get(all.places.get(name)));
        }
        System.out.println();
        System.out.println(lasts(new int[] {5, 7, 5, -1}, new int[] {5, 7, -1, 0}) + "; " + lasts(new int[0], new int[] {1}));
        System.out.println(pair(new int[] {3, 9, 4, 6}, 10) + " " + pair(new int[] {5}, 10) + " " + pair(new int[0], 0));
        System.out.println(widest(new int[] {3, 1, 2}) + " " + widest(new int[0]) + " " + widest(new int[] {0}));
    }
}
