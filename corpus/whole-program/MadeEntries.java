import java.util.*;

/** Entries that the program makes itself. */
public class MadeEntries {
    static Map.Entry<String, Integer> longest(List<String> words) {
        Map.Entry<String, Integer> best = new AbstractMap.SimpleEntry<>("", 0);
        for (String w : words) {
            if (w.length() > best.getValue()) {
                best = new AbstractMap.SimpleImmutableEntry<>(w, w.length());
            }
        }
        return best;
    }

    public static void main(String[] args) {
        Map.Entry<String, Integer> best = longest(List.of("a", "word", "or", "three"));
        System.out.println(best.getKey() + " " + best.getValue());
        PriorityQueue<Map.Entry<String, Integer>> queue = new PriorityQueue<>(Map.Entry.comparingByValue());
        for (String w : new String[] {"ccc", "a", "bb"}) {
            queue.add(new AbstractMap.SimpleEntry<>(w, w.length()));
        }
        while (!queue.isEmpty()) {
            Map.Entry<String, Integer> e = queue.poll();
            System.out.println(e.getKey() + "=" + e.getValue());
        }
    }
}
