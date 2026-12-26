import java.util.Arrays;
import java.util.Comparator;
import java.util.List;
import java.util.Map;
import java.util.TreeMap;
import java.util.TreeSet;

// Sorted maps and sets of what has another order by itself: texts whatever the case of their letters,
// or by their lengths, and numbers by how far they are from a place.
public class OrdersOfTheirOwn {
    private final Map<String, String> headers = new TreeMap<>(String.CASE_INSENSITIVE_ORDER);

    void put(String name, String value) {
        String old = headers.put(name, value);
        if (old != null) {
            headers.put(name, old + ", " + value);
        }
    }

    String get(String name) {
        return headers.containsKey(name) ? headers.get(name) : "none";
    }

    String all() {
        StringBuilder out = new StringBuilder();
        for (Map.Entry<String, String> e : headers.entrySet()) {
            out.append(e.getKey()).append('=').append(e.getValue()).append(';');
        }
        return out.toString();
    }

    static TreeSet<String> byLength(List<String> words) {
        TreeSet<String> sorted = new TreeSet<>(Comparator.comparing(String::length).thenComparing(Comparator.naturalOrder()));
        sorted.addAll(words);
        return sorted;
    }

    static int nearest(int[] numbers, int most) {
        TreeSet<Integer> near = new TreeSet<>((a, b) -> Math.abs(a - 10) != Math.abs(b - 10)
                ? Integer.compare(Math.abs(a - 10), Math.abs(b - 10)) : Integer.compare(a, b));
        for (int n : numbers) {
            near.add(n);
            if (near.size() > most) {
                near.pollLast();
            }
        }
        int sum = 0;
        for (int n : near) {
            sum = sum * 100 + n;
        }
        return sum;
    }

    public static void main(String[] args) {
        OrdersOfTheirOwn request = new OrdersOfTheirOwn();
        request.put("Host", "here");
        request.put("accept", "text");
        request.put("ACCEPT", "html");
        System.out.println(request.get("Accept") + " " + request.get("HOST") + " " + request.get("Cookie"));
        System.out.println(request.all() + " " + request.headers.size());
        TreeSet<String> words = byLength(Arrays.asList("pear", "fig", "banana", "kiwi", "fig", "date"));
        System.out.println(words);
        System.out.println(words.first() + " " + words.last() + " " + words.contains("kiwi") + " " + words.contains("plum"));
        System.out.println(words.ceiling("aaaa") + " " + words.higher("banana") + " " + words.floor("a"));
        words.remove("date");
        for (String word : words) {
            System.out.print(word.toUpperCase() + " ");
        }
        System.out.println(words.stream().mapToInt(String::length).sum());
        System.out.println(nearest(new int[] {1, 9, 30, 12, 8, 14}, 3));
        Map<String, Integer> counts = new TreeMap<>(Comparator.comparing(String::length));
        for (String word : new String[] {"to", "be", "or", "not", "that", "is"}) {
            counts.merge(word, 1, Integer::sum);
        }
        counts.computeIfAbsent("question", key -> key.length());
        System.out.println(counts);
        counts.forEach((word, n) -> System.out.print(word + n + " "));
        System.out.println();
    }
}
