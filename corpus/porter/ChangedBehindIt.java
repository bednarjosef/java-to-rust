import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.function.Supplier;

/** What a call is given is worked out one after the other, and a later part can change what an earlier one gave. */
public class ChangedBehindIt {
    static class Counter {
        int count;
        int limit = 3;

        int next() {
            return ++count;
        }

        int raise(int by) {
            limit += by;
            return limit;
        }
    }

    static class Node {
        final int size;
        final Node parent;
        final List<Node> kids = new ArrayList<>();

        Node(Node parent) {
            this.parent = parent;
            this.size = parent == null ? 0 : parent.kids.size();
            if (parent != null) {
                parent.kids.add(this);
            }
        }
    }

    static class Key {
        static int made;
        final String name;

        Key(String name) {
            this.name = name;
            made++;
        }

        @Override
        public boolean equals(Object o) {
            return o instanceof Key k && k.name.equals(name);
        }

        @Override
        public int hashCode() {
            return name.hashCode();
        }
    }

    static String score(Counter c, int count, int next) {
        return c.count + ":" + count + ":" + next;
    }

    static String limits(int limit, int raised, Counter c) {
        return limit + "<" + raised + "=" + c.limit;
    }

    static String grown(int before, Node child, List<Node> kids) {
        return before + "->" + kids.size() + " at " + child.size;
    }

    static Supplier<Integer> later(Map<String, Integer> stock, String name) {
        if (stock.containsKey(name)) {
            return () -> stock.get(name);
        }
        return () -> -1;
    }

    static int shifted(int[] data) {
        System.arraycopy(data, 1, data, 0, data.length - 1);
        return data[0];
    }

    static void keys(Map<Key, Integer> known, String name) {
        if (!known.containsKey(new Key(name))) {
            known.put(new Key(name), known.size());
        }
        System.out.println(name + " " + known.get(new Key(name)) + " after " + Key.made);
    }

    static List<Integer> joined(List<Integer> own, boolean mine) {
        List<Integer> l = new ArrayList<>();
        if (mine) {
            l = own;
        }
        l.add(own.size());
        return l;
    }

    public static void main(String[] args) {
        Counter c = new Counter();
        System.out.println(score(c, c.count, c.next()) + " " + score(c, c.count, c.next()));
        System.out.println(limits(c.limit, c.raise(2), c) + " " + limits(c.limit, c.raise(5), c));
        Node root = new Node(null);
        System.out.println(grown(root.kids.size(), new Node(root), root.kids));
        System.out.println(grown(root.kids.size(), new Node(root), root.kids));
        Map<String, Integer> stock = new HashMap<>();
        stock.put("nut", 1);
        Supplier<Integer> nuts = later(stock, "nut");
        Supplier<Integer> bolts = later(stock, "bolt");
        stock.put("nut", 2);
        stock.put("bolt", 5);
        System.out.println(nuts.get() + " " + bolts.get());
        int[] data = {1, 20, 300, 4000};
        data[0] += shifted(data);
        System.out.println(data[0] + " " + data[1] + " " + data[3]);
        data[0] += shifted(data);
        System.out.println(data[0] + " " + data[1] + " " + data[3]);
        Map<Key, Integer> known = new HashMap<>();
        for (String name : List.of("a", "b", "a")) {
            keys(known, name);
        }
        List<Integer> own = new ArrayList<>(List.of(7));
        System.out.println(joined(own, false) + " " + own + " " + joined(own, true) + " " + own);
    }
}
