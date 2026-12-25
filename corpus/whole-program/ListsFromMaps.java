import java.util.*;
/** Lists that maps hold, given as they are found, and missing where they are not. */
public class ListsFromMaps {
    static List<Integer> read(Map<Integer, List<Integer>> a, int key) { return a.get(key); }
    static List<Integer> either(Map<Integer, List<Integer>> a, Map<Integer, List<Integer>> b, boolean first, int key) {
        return (first ? a : b).get(key);
    }
    static List<Integer> last(List<List<Integer>> a) { return a.isEmpty() ? null : a.get(a.size() - 1); }
    static List<Integer> named(Map<Integer, List<Integer>> a, int key) { List<Integer> x = a.get(key); if (x == null && key > 3) x = a.get(key - 1); return x; }
    public static void main(String[] args) {
        Map<Integer, List<Integer>> a = new TreeMap<>(), b = new HashMap<>();
        for (int i = 0; i < 5; i++) { a.put(i, new ArrayList<>(List.of(i, i * i))); b.put(i * 2, new ArrayList<>(List.of(i))); }
        List<List<Integer>> c = new ArrayList<>(a.values());
        for (int i = 0; i < 7; i++) {
            List<Integer> r = read(a, i);
            System.out.println(r + " " + either(a, b, i % 2 == 0, i) + " " + (r == null ? 0 : r.size()) + " " + named(a, i));
        }
        System.out.println(last(c) + " " + last(new ArrayList<>()));
        System.out.println((-1L >>> 60) + " " + (-1 >>> 28) + " " + (-9L >>> 61) + " " + (-1L >>> 63 - args.length));
    }
}
