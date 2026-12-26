import java.util.*;

/** A table of the library with a method of the program's own, handed on as a plain one. */
public class OwnTable {
    static class Counted extends LinkedHashMap<String, Integer> {
        private static final long serialVersionUID = 1L;
        void add(String word) { put(word, getOrDefault(word, 0) + 1); }
    }
    static class Longest extends LinkedHashMap<Integer, String> {
        private static final long serialVersionUID = 1L;
        void take(String word) {
            String old = get(word.length());
            if (old == null || old.compareTo(word) < 0) put(word.length(), word);
        }
    }
    static Map<String, Integer> count(String text) {
        Counted counted = new Counted();
        for (String word : text.split(" ")) counted.add(word);
        return counted;
    }
    static Map<Integer, String> longest(String text) {
        Longest found = new Longest();
        for (String word : text.split(" ")) found.take(word);
        return found;
    }
    public static void main(String[] args) {
        Map<String, Integer> all = count("a b a c b a");
        for (Map.Entry<String, Integer> e : all.entrySet()) System.out.print(e.getKey() + e.getValue() + " ");
        System.out.println(all.size());
        System.out.println(longest("one three two seven to"));
    }
}
