import java.util.ArrayDeque;
import java.util.ArrayList;
import java.util.Deque;
import java.util.List;

public class TakenAtOnce {
    static class Node {
        int key;
        Node left;
        Node right;

        Node(int key) {
            this.key = key;
        }
    }

    private final Deque<Integer> waiting = new ArrayDeque<>();
    private final List<String> undo = new ArrayList<>();
    Node root;

    int next() {
        if (waiting.isEmpty()) {
            throw new IllegalStateException("no one waits");
        }
        return waiting.poll();
    }

    Integer maybe() {
        if (waiting.isEmpty()) {
            return null;
        }
        return waiting.poll();
    }

    String back() {
        if (undo.isEmpty()) {
            return "nothing";
        }
        String last = undo.remove(undo.size() - 1);
        return last + "!";
    }

    int serve(int times) {
        int sum = 0;
        for (int i = 0; i < times; i++) {
            if (!waiting.isEmpty()) {
                int one = waiting.poll();
                sum += one;
            } else {
                sum -= 1;
            }
        }
        return sum;
    }

    static void reverse(Deque<Integer> queue) {
        if (queue.isEmpty()) {
            return;
        }
        int front = queue.poll();
        reverse(queue);
        queue.add(front);
    }

    Integer rootKey() {
        if (root == null) {
            return null;
        }
        Node at = root;
        while (at.left != null) {
            at = at.left;
        }
        return at.key;
    }

    int leftKey() {
        if (root == null) {
            throw new IllegalArgumentException("empty tree");
        }
        return root.left == null ? -1 : root.left.key;
    }

    public static void main(String[] args) {
        TakenAtOnce t = new TakenAtOnce();
        System.out.println(t.maybe() + " " + t.back() + " " + t.serve(2) + " " + t.rootKey());
        for (int i = 1; i < 8; i++) {
            t.waiting.add(i * i);
            t.undo.add("step " + i);
        }
        reverse(t.waiting);
        System.out.println(t.next() + " " + t.maybe() + " " + t.back() + " " + t.back() + " " + t.serve(3));
        try {
            System.out.println(t.next() + t.next());
            System.out.println(t.next());
        } catch (IllegalStateException e) {
            System.out.println(e.getMessage());
        }
        try {
            System.out.println(t.leftKey());
        } catch (IllegalArgumentException e) {
            System.out.println(e.getMessage());
        }
        t.root = new Node(4);
        t.root.left = new Node(2);
        System.out.println(t.leftKey() + " " + t.rootKey());
    }
}
