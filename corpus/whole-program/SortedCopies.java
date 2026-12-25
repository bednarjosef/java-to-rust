import java.util.*;

/** Maps and sets that are copied only to be sorted for a loop or a text. */
public class SortedCopies {
    public static void main(String[] args) {
        Map<String, Integer> m = new HashMap<>();
        for (String w : "the quick brown fox jumps over the lazy dog".split(" ")) m.merge(w, 1, Integer::sum);
        System.out.println(new TreeMap<>(m));
        Set<String> s = new HashSet<>(m.keySet());
        System.out.println(new TreeSet<>(s));
        for (String k : new TreeSet<>(s)) System.out.print(k + " ");
        System.out.println();
        for (Map.Entry<String, Integer> e : new TreeMap<>(m).entrySet()) System.out.print(e.getKey() + e.getValue() + " ");
        System.out.println();
        Map<String, List<Integer>> by = new HashMap<>();
        for (String k : s) by.computeIfAbsent(k.substring(0, 1), x -> new ArrayList<>()).add(k.length());
        System.out.println(new TreeMap<>(by));
    }
}
