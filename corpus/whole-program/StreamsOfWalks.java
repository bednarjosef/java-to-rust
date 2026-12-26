import java.util.*;
import java.util.stream.*;

/** Streams of iterators of the program, which methods give before anything of them is asked. */
public class StreamsOfWalks {
    static class Node {
        final String name; Node first, next, parent;
        Node(String name, Node... inner) {
            this.name = name;
            Node last = null;
            for (Node n : inner) { n.parent = this; if (last == null) first = n; else last.next = n; last = n; }
        }
        Stream<Node> all() { return Walks.stream(new Down(this)); }
    }
    static class Down implements Iterator<Node> {
        private final Node root; private Node at;
        Down(Node root) { this.root = root; this.at = root; }
        @Override public boolean hasNext() { return at != null; }
        @Override public Node next() {
            Node now = at;
            if (at.first != null) at = at.first;
            else {
                while (at != root && at.next == null) at = at.parent;
                at = at == root ? null : at.next;
            }
            return now;
        }
    }
    static class Walks {
        static <T> Stream<T> stream(Iterator<T> walk) {
            Spliterator<T> parts = parts(walk);
            return StreamSupport.stream(parts, false);
        }
        static <T> Spliterator<T> parts(Iterator<T> walk) {
            return Spliterators.spliteratorUnknownSize(walk, Spliterator.ORDERED | Spliterator.NONNULL);
        }
    }
    public static void main(String[] args) {
        Node root = new Node("a", new Node("b", new Node("c")), new Node("dd"), new Node("e", new Node("ff"), new Node("g")));
        System.out.println(root.all().map(n -> n.name).collect(Collectors.joining(" ")));
        System.out.println(root.all().filter(n -> n.name.length() > 1).count() + " " + root.first.all().skip(1).findFirst().get().name);
        System.out.println(StreamSupport.stream(List.of(3, 4).spliterator(), false).mapToInt(i -> i).sum());
    }
}
