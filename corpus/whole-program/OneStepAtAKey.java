import java.util.*;

/** What is under a key of a map, with something put there first where nothing is. */
public class OneStepAtAKey {
    static class Shelf {
        final String label;
        int books;
        final List<Shelf> beside = new ArrayList<>();

        Shelf(String label) {
            this.label = label;
        }
    }

    enum Kind { SHORT, LONG }

    private final Map<String, Shelf> shelves = new TreeMap<>();
    private final Map<Integer, List<String>> byLength = new TreeMap<>();
    private final Map<Kind, Set<Character>> firsts = new EnumMap<>(Kind.class);
    private final Map<Character, Integer> letters = new TreeMap<>();
    private final Set<Integer> seen = new HashSet<>();

    /** An object that others know, too. */
    Shelf shelf(String label) {
        Shelf s = shelves.get(label);
        if (s == null) {
            s = new Shelf(label);
            shelves.put(label, s);
        }
        s.books++;
        return s;
    }

    void group(String word) {
        List<String> same = byLength.get(word.length());
        if (same == null) {
            same = new ArrayList<>();
            byLength.put(word.length(), same);
        }
        same.add(word);
        Kind kind = word.length() > 3 ? Kind.LONG : Kind.SHORT;
        if (!firsts.containsKey(kind)) {
            firsts.put(kind, new TreeSet<>());
        }
        firsts.get(kind).add(word.charAt(0));
    }

    void count(String word) {
        for (char c : word.toCharArray()) {
            if (letters.containsKey(c)) {
                letters.put(c, letters.get(c) + 1);
            } else {
                letters.put(c, 1);
            }
        }
    }

    /** The last one counts for two. */
    int last(String word) {
        char c = word.charAt(word.length() - 1);
        Integer n = letters.get(c);
        if (n == null) {
            n = 0;
        }
        letters.put(c, n + 1);
        return n;
    }

    int many(char c) {
        if (letters.containsKey(c)) {
            return letters.get(c);
        }
        return -1;
    }

    boolean fresh(int n) {
        if (seen.contains(n)) {
            return false;
        }
        seen.add(n);
        return true;
    }

    static Map<String, List<Integer>> places(String[] words) {
        Map<String, List<Integer>> all = new TreeMap<>();
        for (int i = 0; i < words.length; i++) {
            if (all.containsKey(words[i])) {
                all.get(words[i]).add(i);
            } else {
                List<Integer> one = new ArrayList<>();
                one.add(i);
                all.put(words[i], one);
            }
        }
        return all;
    }

    /** The second list is not the one that the map keeps. */
    static int twoLists(Map<Integer, List<Integer>> all, int k) {
        List<Integer> found = all.get(k);
        if (found == null) {
            found = new ArrayList<>();
            all.put(k, new ArrayList<>());
        }
        found.add(k);
        return all.get(k).size();
    }

    public static void main(String[] args) {
        OneStepAtAKey all = new OneStepAtAKey();
        String[] words = "the cat and the dog and the others hear that".split(" ");
        Shelf before = null;
        for (String w : words) {
            all.group(w);
            all.count(w);
            Shelf s = all.shelf(w);
            if (before != null) {
                s.beside.add(before);
            }
            before = s;
        }
        System.out.println(all.byLength + " " + all.firsts + " " + all.letters);
        System.out.println(all.last("tea") + " " + all.last("tax") + " " + all.last("tax"));
        System.out.println(all.many('x') + " " + all.many('q') + " " + all.fresh(3) + " " + all.fresh(3));
        for (Shelf s : all.shelves.values()) {
            System.out.print(s.label + s.books);
            for (Shelf b : s.beside) {
                System.out.print(" " + b.label + b.books);
            }
            System.out.println();
        }
        System.out.println(places(words));
        Map<Integer, List<Integer>> lists = new HashMap<>();
        System.out.println(twoLists(lists, 4) + " " + twoLists(lists, 4) + " " + twoLists(lists, 4));
    }
}
