import java.util.ArrayDeque;
import java.util.Deque;
import java.util.HashMap;
import java.util.LinkedList;
import java.util.Map;
import java.util.Queue;

// What a test, a queue or a map shows to be there goes on as a value of its own; what could still
// be missing does not.
public class ValuesThatAreThere {
    static class Node {
        final String name;
        Node next;
        Node target;

        Node(String name) {
            this.name = name;
        }

        int distanceTo(Node other) {
            return other.name.length() - name.length();
        }

        // Only some ways through this one need the other.
        String meet(Node other, boolean shy) {
            if (shy) {
                return name + " hides";
            }
            return name + " meets " + other.name;
        }

        String describe(Node other) {
            System.out.println("describing");
            return other == null ? "nobody" : other.name;
        }

        void drop() {
            target = null;
        }

        String chase() {
            if (target == null) {
                return "idle";
            }
            int d = distanceTo(target);
            drop();
            return d + " " + describe(target);
        }

        String settle() {
            if (target == null || distanceTo(target) > 3) {
                target = next;
            }
            if (target == null) {
                return name + " alone";
            }
            return name + " with " + target.name + " " + distanceTo(target);
        }
    }

    static int length(Map<String, String> m, String key) {
        if (m.containsKey(key)) {
            String s = m.get(key);
            return s == null ? -1 : s.length();
        }
        return 0;
    }

    public static void main(String[] args) {
        Node a = new Node("ann");
        Node b = new Node("bernard");
        a.next = b;
        System.out.println(a.settle());
        System.out.println(b.settle());
        System.out.println(a.settle());
        System.out.println(a.chase() + ", then " + a.chase());
        System.out.println(a.meet(null, true) + "; " + a.meet(b, false));
        System.out.println(a.describe(null) + " " + a.describe(b));
        Deque<Node> open = new ArrayDeque<>();
        open.add(a);
        int seen = 0;
        while (!open.isEmpty()) {
            Node n = open.poll();
            seen += a.distanceTo(n) + 1;
            if (n.next != null) {
                open.add(n.next);
            }
        }
        System.out.println(seen);
        Queue<Node> holes = new LinkedList<>();
        holes.add(null);
        holes.add(b);
        while (!holes.isEmpty()) {
            Node n = holes.poll();
            System.out.println(n == null ? "hole" : n.name);
        }
        Map<String, String> m = new HashMap<>();
        m.put("x", null);
        m.put("y", "yes");
        System.out.println(length(m, "x") + " " + length(m, "y") + " " + length(m, "z"));
    }
}
