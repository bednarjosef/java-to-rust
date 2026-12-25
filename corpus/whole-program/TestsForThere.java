import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

/** Tests for whether something is there, together with what uses it. */
public class TestsForThere {
    static class Node {
        final String name;
        final List<Integer> values = new ArrayList<>();
        Node next;

        Node(String name) {
            this.name = name;
        }

        boolean isEmpty() {
            return values.isEmpty();
        }
    }

    static final Map<String, Node> NODES = new HashMap<>();
    static int asked = 0;

    static Node look(String name) {
        asked++;
        return NODES.get(name);
    }

    static int first(String name) {
        Node node = NODES.get(name);
        return node == null || node.isEmpty() ? -1 : node.values.get(0);
    }

    static boolean idle(String name) {
        Node node = NODES.get(name);
        return node == null || node.values.size() < 2 || node.next == null;
    }

    static boolean leads(Node node, String to) {
        return node != null && node.next != null && node.next.name.equals(to);
    }

    static void add(String name, int value) {
        Node node = look(name);
        if (node != null) {
            node.values.add(value);
        } else {
            System.out.println("no " + name);
        }
    }

    static String describe(String name) {
        Node node = look(name);
        if (node == null || node.isEmpty()) {
            return name + " has nothing";
        }
        return name + " has " + node.values.size();
    }

    static String shorten(String text) {
        if (text == null || text.length() < 5) {
            System.out.println("short");
        } else {
            System.out.println(text.substring(0, 5));
            return text + "!";
        }
        return text;
    }

    public static void main(String[] args) {
        Node a = new Node("a");
        Node b = new Node("b");
        a.next = b;
        NODES.put("a", a);
        NODES.put("b", b);
        add("a", 7);
        add("a", 8);
        add("c", 9);
        for (String name : new String[] {"a", "b", "c"}) {
            System.out.println(first(name) + " " + idle(name) + " " + leads(NODES.get(name), "b") + " " + describe(name));
        }
        System.out.println(shorten("a long text") + shorten("tiny") + shorten(null));
        System.out.println(asked);
    }
}
