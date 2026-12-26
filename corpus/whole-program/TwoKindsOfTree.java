import java.util.*;

/** A class with type parameters that is used with two kinds of arguments, and what it goes over itself with. */
public class TwoKindsOfTree<K extends Comparable<K>, V> implements Iterable<TwoKindsOfTree.Pair<K, V>> {
    record Pair<A, B>(A first, B second) {
        @Override public String toString() { return first + "=" + second; }
    }

    private static class Node<K, V> {
        final K key;
        V value;
        Node<K, V> left, right;

        Node(K key, V value) {
            this.key = key;
            this.value = value;
        }
    }

    private Node<K, V> root;
    private int size;

    void put(K key, V value) { root = put(root, key, value); }

    private Node<K, V> put(Node<K, V> n, K key, V value) {
        if (n == null) {
            size++;
            return new Node<>(key, value);
        }
        int c = key.compareTo(n.key);
        if (c < 0) n.left = put(n.left, key, value);
        else if (c > 0) n.right = put(n.right, key, value);
        else n.value = value;
        return n;
    }

    V get(K key) {
        Node<K, V> n = root;
        while (n != null) {
            int c = key.compareTo(n.key);
            if (c == 0) return n.value;
            n = c < 0 ? n.left : n.right;
        }
        return null;
    }

    /** The one of a node's two sides that is there. */
    static <K, V> Node<K, V> side(Node<K, V> n) { return n.left != null ? n.left : n.right; }

    @Override public Iterator<Pair<K, V>> iterator() {
        Deque<Node<K, V>> stack = new ArrayDeque<>();
        for (Node<K, V> n = root; n != null; n = n.left) stack.push(n);
        return new Iterator<>() {
            @Override public boolean hasNext() { return !stack.isEmpty(); }

            @Override public Pair<K, V> next() {
                if (stack.isEmpty()) throw new NoSuchElementException();
                Node<K, V> n = stack.pop();
                for (Node<K, V> m = n.right; m != null; m = m.left) stack.push(m);
                return new Pair<>(n.key, n.value);
            }
        };
    }

    public static void main(String[] args) {
        TwoKindsOfTree<String, Integer> words = new TwoKindsOfTree<>();
        for (String w : "the quick brown fox jumps over the lazy dog and the cat".split(" ")) {
            Integer n = words.get(w);
            words.put(w, n == null ? 1 : n + 1);
        }
        for (Pair<String, Integer> p : words) System.out.print(p + " ");
        System.out.println(words.size + " " + words.get("the") + " " + words.get("bird") + " " + side(words.root).key);
        TwoKindsOfTree<Integer, String> numbers = new TwoKindsOfTree<>();
        for (int i = 0; i < 10; i++) numbers.put(i * 7 % 10, "v" + i);
        for (Pair<Integer, String> p : numbers) {
            if (p.first() > 5) break;
            System.out.print(p + " ");
        }
        System.out.println(numbers.size + " " + side(numbers.root).key);
    }
}
