import java.util.*;

/** A tree in a queue ordered by weight, walked bit by bit. */
public class HuffmanCoder {
    static abstract class Node implements Comparable<Node> {
        final int weight;
        Node(int weight) { this.weight = weight; }
        public int compareTo(Node other) { return Integer.compare(weight, other.weight); }
        abstract void assign(String prefix, Map<Character, String> codes);
    }

    static class Leaf extends Node {
        final char symbol;
        Leaf(char symbol, int weight) { super(weight); this.symbol = symbol; }
        void assign(String prefix, Map<Character, String> codes) {
            codes.put(symbol, prefix.isEmpty() ? "0" : prefix);
        }
    }

    static class Inner extends Node {
        final Node left, right;
        Inner(Node left, Node right) { super(left.weight + right.weight); this.left = left; this.right = right; }
        void assign(String prefix, Map<Character, String> codes) {
            left.assign(prefix + "0", codes);
            right.assign(prefix + "1", codes);
        }
    }

    private final Node root;
    private final Map<Character, String> codes = new TreeMap<>();

    HuffmanCoder(String sample) {
        Map<Character, Integer> counts = new TreeMap<>();
        for (char c : sample.toCharArray()) counts.merge(c, 1, Integer::sum);
        PriorityQueue<Node> queue = new PriorityQueue<>();
        for (Map.Entry<Character, Integer> e : counts.entrySet()) {
            queue.add(new Leaf(e.getKey(), e.getValue()));
        }
        while (queue.size() > 1) {
            Node a = queue.poll();
            Node b = queue.poll();
            queue.add(new Inner(a, b));
        }
        root = queue.poll();
        root.assign("", codes);
    }

    String encode(String text) {
        StringBuilder out = new StringBuilder();
        for (int i = 0; i < text.length(); i++) {
            String code = codes.get(text.charAt(i));
            if (code == null) throw new IllegalArgumentException("no code for '" + text.charAt(i) + "'");
            out.append(code);
        }
        return out.toString();
    }

    String decode(String bits) {
        StringBuilder out = new StringBuilder();
        Node at = root;
        for (char bit : bits.toCharArray()) {
            if (at instanceof Inner) {
                Inner inner = (Inner) at;
                at = bit == '0' ? inner.left : inner.right;
            }
            if (at instanceof Leaf) {
                out.append(((Leaf) at).symbol);
                at = root;
            }
        }
        return out.toString();
    }

    public static void main(String[] args) {
        String text = "she sells sea shells by the sea shore";
        HuffmanCoder coder = new HuffmanCoder(text);
        String bits = coder.encode(text);
        System.out.println(coder.decode(bits).equals(text));
        System.out.println(bits.length() + " bits instead of " + text.length() * 8);
        System.out.println(coder.codes.size() + " symbols");
        try {
            coder.encode("zebra");
        } catch (IllegalArgumentException e) {
            System.out.println(e.getMessage());
        }
        StringBuilder big = new StringBuilder();
        for (int i = 0; i < 2000; i++) big.append(text, i % 20, 20 + i % 17);
        HuffmanCoder second = new HuffmanCoder(big.toString());
        String packed = second.encode(big.toString());
        System.out.printf("ratio %.3f%n", packed.length() / (big.length() * 8.0));
        System.out.println(second.decode(packed).contentEquals(big));
    }
}
