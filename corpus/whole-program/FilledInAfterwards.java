import java.util.ArrayDeque;
import java.util.ArrayList;
import java.util.Deque;
import java.util.List;
import java.util.PriorityQueue;

/** Objects that are made empty and get their fields right after. */
public class FilledInAfterwards {
    static class Tree {
        int weight;
        char letter;
        Tree left;
        Tree right;

        Tree(char letter, int weight) {
            this.letter = letter;
            this.weight = weight;
        }

        Tree() {
            this.left = null;
            this.right = null;
        }

        int depth() {
            return left == null ? 0 : 1 + Math.max(left.depth(), right.depth());
        }
    }

    /** Two constructors that give the fields in different orders. */
    static class Span {
        final int from;
        final int to;

        Span(int length) {
            from = 0;
            to = length;
        }

        Span(int to, int length) {
            this.to = to;
            this.from = to - length;
        }

        @Override
        public String toString() {
            return "[" + from + ".." + to + ")";
        }
    }

    static class Order {
        static int next = 1;
        int number;
        String what;
        double price;
        List<String> notes = new ArrayList<>();
        boolean sent;
    }

    static Tree tree(String letters, int[] weights) {
        PriorityQueue<Tree> queue = new PriorityQueue<>((a, b) -> a.weight - b.weight);
        for (int i = 0; i < letters.length(); i++) {
            Tree leaf = new Tree(letters.charAt(i), weights[i]);
            queue.add(leaf);
        }
        while (queue.size() > 1) {
            Tree a = queue.poll();
            Tree b = queue.poll();
            Tree both = new Tree();
            both.letter = '-';
            both.weight = a.weight + b.weight;
            both.left = a;
            both.right = b;
            queue.add(both);
        }
        return queue.poll();
    }

    static Order order(String what, double price) {
        Order order = new Order();
        order.number = Order.next++;
        order.what = what;
        order.price = price;
        if (price > 10) {
            order.notes.add("dear");
        }
        return order;
    }

    static void print(Tree tree, String path) {
        if (tree.left == null) {
            System.out.println(tree.letter + " " + path);
            return;
        }
        print(tree.left, path + 0);
        print(tree.right, path + 1);
    }

    public static void main(String[] args) {
        Tree tree = tree("abcdef", new int[] {5, 9, 12, 13, 16, 45});
        System.out.println(tree.weight + " " + tree.depth());
        print(tree, "");

        System.out.println(new Span(4) + " " + new Span(9, 2));

        List<Order> orders = new ArrayList<>();
        orders.add(order("tea", 3.5));
        orders.add(order("pot", 24.25));
        orders.get(0).sent = true;
        for (Order o : orders) {
            System.out.println(o.number + " " + o.what + " " + o.price + " " + o.notes + " " + o.sent);
        }

        Deque<Span> spans = new ArrayDeque<>();
        for (int i = 1; i < 4; i++) {
            Span span = new Span(i * i, i);
            spans.push(span);
        }
        System.out.println(spans);
    }
}
