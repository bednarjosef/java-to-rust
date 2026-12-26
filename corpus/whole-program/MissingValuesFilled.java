import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

public class MissingValuesFilled {
    static class Node {
        final String name;
        final Map<Character, Node> next = new HashMap<>();
        int count;

        Node(String name) {
            this.name = name;
        }
    }

    private final List<Node> nodes = new ArrayList<>();
    private final Node root = new Node("");

    Node named(String name) {
        Node found = null;
        for (Node node : nodes) {
            if (node.name.equals(name)) {
                found = node;
            }
        }
        if (found == null) {
            found = new Node(name);
            nodes.add(found);
        }
        found.count++;
        return found;
    }

    void insert(String word) {
        Node at = root;
        for (char c : word.toCharArray()) {
            Node node = at.next.get(c);
            if (node == null) {
                node = new Node(at.name + c);
                at.next.put(c, node);
            }
            node.count++;
            at = node;
        }
    }

    static String greet(String name, String mark) {
        if (name == null) {
            name = "you";
        }
        if (mark == null || mark.isEmpty()) {
            mark = "!";
        }
        return "hello " + name + mark + name.length();
    }

    static int cost(Integer price, Integer count) {
        if (price == null || price < 0) {
            price = 10;
        }
        int all = count == null || count > 99 ? 1 : count;
        return price * all;
    }

    private String title;
    private List<String> notes;

    void note(String text) {
        if (notes == null) {
            notes = new ArrayList<>();
        }
        notes.add(text);
        if (title == null) {
            title = text;
        }
    }

    static StringBuilder shown(StringBuilder out, List<String> all) {
        if (out == null) {
            out = new StringBuilder("[");
        }
        if (all == null) {
            all = List.of("none");
        }
        for (String one : all) {
            out.append(one).append(' ');
        }
        return out;
    }

    static int size(int[] given, int least) {
        int[] all = given;
        if (all == null) {
            all = new int[least];
            all[0] = 3;
        }
        int sum = 0;
        for (int a : all) {
            sum += a;
        }
        return sum + all.length;
    }

    public static void main(String[] args) {
        MissingValuesFilled f = new MissingValuesFilled();
        f.named("a");
        f.named("b");
        f.named("a");
        for (Node n : f.nodes) {
            System.out.println(n.name + " " + n.count);
        }
        f.insert("car");
        f.insert("cat");
        Node c = f.root.next.get('c').next.get('a');
        System.out.println(c.name + " " + c.count + " " + c.next.size());
        System.out.println(greet(null, null) + greet("me", "") + greet("us", "?"));
        System.out.println(cost(null, 3) + " " + cost(-3, null) + " " + cost(5, 100) + " " + cost(5, 2));
        f.note("first");
        f.note("second");
        System.out.println(f.title + " " + f.notes);
        System.out.println(shown(null, f.notes).append(shown(new StringBuilder("+"), null)));
        System.out.println(size(null, 4) + " " + size(new int[] {1, 2}, 9));
    }
}
