import java.util.ArrayList;
import java.util.Collections;
import java.util.Comparator;
import java.util.Iterator;
import java.util.List;
import java.util.Map;
import java.util.NavigableMap;
import java.util.TreeMap;
import java.util.TreeSet;
import java.util.stream.Collectors;

/** Sorted maps and sets that have the greatest first. */
public class ReversedTrees {
    private final NavigableMap<Integer, List<String>> byScore = new TreeMap<>(Comparator.reverseOrder());

    void add(String name, int score) {
        byScore.computeIfAbsent(score, k -> new ArrayList<>()).add(name);
    }

    List<String> best(int n) {
        List<String> out = new ArrayList<>();
        for (Map.Entry<Integer, List<String>> e : byScore.entrySet()) {
            for (String name : e.getValue()) {
                if (out.size() == n) return out;
                out.add(name + ":" + e.getKey());
            }
        }
        return out;
    }

    String around(int score) {
        return byScore.floorKey(score) + " " + byScore.ceilingKey(score) + " " + byScore.higherKey(score)
                + " " + byScore.lowerKey(score);
    }

    public static void main(String[] args) {
        ReversedTrees table = new ReversedTrees();
        table.add("ann", 30);
        table.add("bob", 50);
        table.add("cid", 40);
        table.add("dan", 50);
        System.out.println(table.best(3) + " " + table.around(40) + " " + table.around(35));
        System.out.println(table.byScore + " " + table.byScore.firstKey() + " " + table.byScore.lastEntry().getValue());
        System.out.println(table.byScore.headMap(40) + " " + table.byScore.tailMap(40) + " " + table.byScore.headMap(40, true));
        table.byScore.forEach((score, names) -> System.out.println(score + " " + names.size()));

        TreeSet<String> words = new TreeSet<>(Collections.reverseOrder());
        for (String w : "the quick brown fox jumps over the lazy dog".split(" ")) words.add(w);
        System.out.println(words + " " + words.first() + " " + words.last() + " " + words.contains("fox") + words.size());
        System.out.println(words.subSet("quick", "fox") + " " + words.higher("lazy") + " " + words.pollFirst());
        System.out.println(words.stream().map(String::toUpperCase).collect(Collectors.joining(",")));
        Iterator<String> it = words.iterator();
        while (it.hasNext()) System.out.print(it.next().charAt(0));
        System.out.println(" " + new ArrayList<>(words).indexOf("dog"));

        TreeMap<String, Integer> counts = new TreeMap<>((a, b) -> b.compareTo(a));
        for (String w : words) counts.merge(w.substring(0, 1), w.length(), Integer::sum);
        System.out.println(counts.keySet() + " " + counts.values() + " " + counts.pollLastEntry().getKey());
    }
}
