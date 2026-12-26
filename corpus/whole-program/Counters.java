import java.util.*;

/** Failures that number themselves, lists with gaps, and maps whose values may be missing. */
public class Counters {
    private static int failures;
    private static final List<String> LOG = new ArrayList<>();

    static class Refused extends RuntimeException {
        final int number;

        Refused(String what) {
            super(what + " #" + ++failures);
            number = failures;
            LOG.add(what);
        }
    }

    static final class Tag {
        final String name;
        final int weight;

        Tag(String name, int weight) {
            this.name = name;
            this.weight = weight;
        }

        @Override
        public boolean equals(Object o) {
            return o instanceof Tag t && t.name.equals(name);
        }

        @Override
        public int hashCode() { return name.hashCode(); }
    }

    static final class Node {
        final String label;
        Node next;

        Node(String label) { this.label = label; }
    }

    static Tag find(List<Tag> tags, String name) {
        for (Tag t : tags) if (t.name.equals(name)) return t;
        return null;
    }

    static String joined(List<String> parts) {
        StringBuilder out = new StringBuilder();
        ListIterator<String> it = parts.listIterator();
        while (it.hasNext()) {
            String part = it.next();
            if (part == null) continue;
            if (out.length() > 0) out.append('+');
            out.append(part);
        }
        return out.toString();
    }

    static int filled(int from, List<Integer> into, int n) {
        for (int i = 0; i < n; i++) into.add(from + i);
        return into.size();
    }

    static int check(int n) {
        if (n % 3 == 0) throw new Refused("three goes into " + n);
        return n * 2;
    }

    public static void main(String[] args) {
        int sum = 0;
        for (int i = 1; i < 8; i++) {
            try {
                sum += check(i);
            } catch (Refused e) {
                System.out.println(e.getMessage() + " " + e.number);
            }
        }
        System.out.println(sum + " " + LOG);

        List<Tag> tags = new ArrayList<>(List.of(new Tag("red", 1), new Tag("blue", 2)));
        for (String name : new String[] {"red", "green"}) {
            Tag tag = find(tags, name);
            System.out.println(name + " " + tags.contains(tag) + " " + tags.contains(new Tag(name, 9)));
        }

        System.out.println(joined(Arrays.asList("a", null, "b", null, "c")));
        List<Integer> numbers = new ArrayList<>(List.of(5));
        System.out.println(filled(numbers.size(), numbers, 3) + " " + numbers);

        Map<String, String> plain = new TreeMap<>(Map.of("a", "1", "b", "2"));
        Map<String, String> open = new TreeMap<>();
        open.put("c", null);
        open.putAll(plain);
        for (Map.Entry<String, String> e : open.entrySet()) System.out.print(e.getKey() + "=" + e.getValue() + " ");
        System.out.println();

        Map<String, Node> nodes = new LinkedHashMap<>();
        Node first = new Node("first");
        nodes.put("one", first);
        nodes.putIfAbsent("two", nodes.get("one"));
        nodes.putIfAbsent("one", new Node("other"));
        nodes.get("two").next = new Node("last");
        System.out.println(nodes.get("one").next.label + " " + (nodes.get("two") == first) + " " + nodes.size());
    }
}
