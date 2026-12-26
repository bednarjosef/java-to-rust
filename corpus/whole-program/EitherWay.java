import java.util.*;

/** Things to go over, some of which are lists and some not. */
public class EitherWay {
    static class Chain<A> extends AbstractCollection<A> {
        final A head;
        final Chain<A> tail;
        Chain(A head, Chain<A> tail) { this.head = head; this.tail = tail; }
        @Override public int size() { return tail == null ? 0 : 1 + tail.size(); }
        @Override public Iterator<A> iterator() {
            return new Iterator<A>() {
                Chain<A> at = Chain.this;
                public boolean hasNext() { return at.tail != null; }
                public A next() { A a = at.head; at = at.tail; return a; }
            };
        }
    }
    interface Node { int value(); }
    record Leaf(int value) implements Node {}
    interface Rows {
        Iterable<? extends Node> first();
        List<? extends Iterable<? extends Node>> rest();
    }
    record Plain(List<Leaf> first, List<List<Leaf>> rest) implements Rows {}
    record Linked(Chain<Leaf> first, List<Chain<Leaf>> rest) implements Rows {}

    static int sum(Iterable<? extends Node> nodes) {
        int n = 0;
        if (nodes != null) for (Node node : nodes) n += node.value();
        return n;
    }
    static int total(Rows rows) {
        int n = sum(rows.first());
        for (Iterable<? extends Node> row : rows.rest()) n = 2 * n + sum(row);
        return n;
    }
    public static void main(String[] args) {
        Chain<Leaf> end = new Chain<>(null, null);
        Chain<Leaf> two = new Chain<>(new Leaf(1), new Chain<>(new Leaf(2), end));
        System.out.println(total(new Linked(two, List.of(two, end))));
        System.out.println(total(new Linked(null, List.of())));
        if (args.length > 3) System.out.println(total(new Plain(List.of(new Leaf(4)), List.of())));
    }
}
