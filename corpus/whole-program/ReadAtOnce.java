import java.util.ArrayDeque;
import java.util.ArrayList;
import java.util.List;

/** Locals that go from one object to the next, each of which has to be there. */
public class ReadAtOnce {
    static final class Node {
        final int key;
        Node left;
        Node right;
        final List<Node> more = new ArrayList<>();

        Node(int key) {
            this.key = key;
        }
    }

    private Node root;

    void add(int key) {
        Node made = new Node(key);
        if (root == null) {
            root = made;
            return;
        }
        Node cur = root;
        while (true) {
            if (key < cur.key) {
                if (cur.left == null) {
                    cur.left = made;
                    return;
                }
                cur = cur.left;
            } else {
                if (cur.right == null) {
                    cur.right = made;
                    return;
                }
                cur = cur.right;
            }
        }
    }

    int least() {
        Node cur = root;
        while (cur.left != null) {
            cur = cur.left;
        }
        return cur.key;
    }

    static int most(Node from) {
        while (from.right != null) {
            from = from.right;
        }
        return from.key;
    }

    int at(String way) {
        Node cur = root;
        for (char c : way.toCharArray()) {
            cur = c == 'l' ? cur.left : cur.right;
        }
        return cur.key;
    }

    boolean has(int key) {
        Node cur = root;
        while (cur != null && cur.key != key) {
            cur = key < cur.key ? cur.left : cur.right;
        }
        return cur != null;
    }

    public static void main(String[] args) {
        ReadAtOnce t = new ReadAtOnce();
        for (int key : new int[] {5, 2, 8, 1, 3, 9, 7}) {
            t.add(key);
        }
        System.out.println(t.least() + " " + most(t.root) + " " + t.at("lr") + " " + t.has(7) + " " + t.has(6));
        try {
            System.out.println(t.at("rr"));
            System.out.println("abc".charAt(args.length + 4));
        } catch (StringIndexOutOfBoundsException e) {
            System.out.println("no letter");
        }
    }
}
