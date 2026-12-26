import java.util.HashMap;
import java.util.Map;

/** Loops that test in the middle whether there is more, and go on to the next one at the end. */
public class WalksThatLeaveInTheMiddle {
    static final class Node {
        final int value;
        Node next;

        Node(int value, Node next) {
            this.value = value;
            this.next = next;
        }
    }

    static int position(Node node, int wanted) {
        int at = 0;
        for (;;) {
            if (node == null) {
                return -1;
            }
            if (node.value == wanted) {
                return at;
            }
            at++;
            node = node.next;
        }
    }

    static String every(Node node, boolean two) {
        StringBuilder out = new StringBuilder();
        while (true) {
            if (node == null) {
                break;
            }
            out.append(node.value).append(' ');
            if (two && node.next != null) {
                node = node.next;
            }
            out.append(node.value).append(", ");
            node = node.next;
        }
        return out.toString();
    }

    static Node skip(Node node, int below) {
        do {
            if (node == null) {
                break;
            }
            if (node.value >= below) {
                return node;
            }
            node = node.next;
        } while (true);
        return new Node(below, null);
    }

    static String root(Map<String, String> parents, String of) {
        String at = of;
        int steps = 0;
        while (true) {
            String parent = parents.get(at);
            if (parent == null) {
                return at + " after " + steps;
            }
            steps += parent.length();
            at = parent;
        }
    }

    static String chain(Map<String, String> next, String at) {
        String out = "";
        while (true) {
            if (at == null) {
                return out + "end";
            }
            out += at + " -> ";
            at = next.get(at);
        }
    }

    public static void main(String[] args) {
        Node list = new Node(3, new Node(5, new Node(8, new Node(13, null))));
        System.out.println(position(list, 8) + " " + position(list, 9) + " " + position(null, 1));
        System.out.println(every(list, false) + every(list, true) + every(null, true));
        System.out.println(skip(list, 6).value + " " + skip(list, 60).value);
        Map<String, String> parents = new HashMap<>(Map.of("leaf", "twig", "twig", "branch", "branch", "tree"));
        System.out.println(root(parents, "leaf") + ", " + root(parents, "tree"));
        System.out.println(chain(parents, "twig") + ", " + chain(parents, null));
    }
}
