import java.util.ArrayList;
import java.util.HashMap;
import java.util.HashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;

/** Nodes of a document whose class says that each is equal to itself alone, as every object is anyway. */
public class EqualToItselfAlone {
    abstract static class Node {
        final String tag;

        Node(String tag) {
            this.tag = tag;
        }

        @Override
        public final boolean equals(Object other) {
            return super.equals(other);
        }

        @Override
        public final int hashCode() {
            return super.hashCode();
        }
    }

    static class Leaf extends Node {
        final String text;

        Leaf(String text) {
            super("leaf");
            this.text = text;
        }
    }

    static class Branch extends Node {
        final List<Node> below = new ArrayList<>();

        Branch(String tag) {
            super(tag);
        }
    }

    private final Map<Node, Integer> sizes = new HashMap<>();
    private final Set<Node> open = new HashSet<>();

    int size(Node node) {
        Integer known = sizes.get(node);
        if (known != null) {
            return known;
        }
        if (open.contains(node)) {
            throw new IllegalStateException(node.tag + " is within itself");
        }
        open.add(node);
        int size = 1;
        if (node instanceof Branch branch) {
            for (Node below : branch.below) {
                size += size(below);
            }
        } else if (node instanceof Leaf leaf) {
            size = leaf.text.length();
        }
        open.remove(node);
        sizes.put(node, size);
        return size;
    }

    public static void main(String[] args) {
        Leaf a = new Leaf("abc");
        Leaf same = new Leaf("abc");
        Branch pair = new Branch("pair");
        pair.below.add(a);
        pair.below.add(same);
        pair.below.add(a);
        Branch top = new Branch("top");
        top.below.add(pair);
        top.below.add(pair);
        EqualToItselfAlone sizes = new EqualToItselfAlone();
        System.out.println(sizes.size(top) + " " + sizes.sizes.size() + " " + a.equals(same) + " " + a.equals(a));
        Branch ring = new Branch("ring");
        ring.below.add(a);
        ring.below.add(ring);
        try {
            System.out.println(sizes.size(ring));
        } catch (IllegalStateException e) {
            System.out.println(e.getMessage());
        }
    }
}
