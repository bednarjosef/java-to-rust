import java.util.ArrayList;
import java.util.Collections;
import java.util.Iterator;
import java.util.List;
import java.util.Map;
import java.util.TreeMap;

/** Merges sorted lists by their iterators, which go from method to method. */
public class HandedIterators {
    private final Map<String, List<Integer>> lists = new TreeMap<>();

    Iterator<Integer> named(String name) {
        List<Integer> found = lists.get(name);
        if (found == null) {
            return Collections.emptyIterator();
        }
        return found.iterator();
    }

    static Integer next(Iterator<Integer> it) {
        return it.hasNext() ? it.next() : null;
    }

    static List<Integer> merged(Iterator<Integer> a, Iterator<Integer> b) {
        List<Integer> out = new ArrayList<>();
        Integer x = next(a);
        Integer y = next(b);
        while (x != null || y != null) {
            if (y == null || x != null && x <= y) {
                out.add(x);
                x = next(a);
            } else {
                out.add(y);
                y = next(b);
            }
        }
        return out;
    }

    public static void main(String[] args) {
        HandedIterators all = new HandedIterators();
        all.lists.put("odd", List.of(1, 3, 5, 9));
        all.lists.put("small", new ArrayList<>(List.of(0, 1, 2, 3)));
        System.out.println(merged(all.named("odd"), all.named("small")));
        System.out.println(merged(all.named("odd"), all.named("none")));
        int sum = 0;
        for (Iterator<Integer> it = all.named("small"); it.hasNext(); ) {
            sum += it.next();
        }
        System.out.println(sum);
        Iterator<Map.Entry<String, List<Integer>>> entries = all.lists.entrySet().iterator();
        while (entries.hasNext()) {
            Map.Entry<String, List<Integer>> e = entries.next();
            System.out.println(e.getKey() + " " + e.getValue().size());
        }
    }
}
