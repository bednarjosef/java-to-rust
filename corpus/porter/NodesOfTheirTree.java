import java.util.*;

public class NodesOfTheirTree {
    static class Tree {
        private Node root;
        private int size;
        private final String name;
        private final List<String> log = new ArrayList<>();

        Tree(String name) { this.name = name; }

        void add(int key, String value) {
            if (root == null) {
                root = new Node(this, key, value);
            } else {
                root.add(key, value);
            }
        }

        String find(int key) { return root == null ? "nothing" : root.find(key); }
        int depth() { return root == null ? 0 : root.depth(); }
        int size() { return size; }

        void eachLarge(int least) {
            for (Node n = root; n != null; n = n.right) {
                if (n.key >= least) log.add(n.describe());
            }
        }

        List<String> log() { return log; }
    }

    static class Node {
        private final Tree tree;
        private final int key;
        private String value;
        private Node left;
        private Node right;

        Node(Tree tree, int key, String value) {
            this.tree = tree;
            this.key = key;
            this.value = value;
            tree.size++;
        }

        void add(int key, String value) {
            if (key == this.key) {
                tree.log.add("changed " + key);
                this.value = value;
            } else if (key < this.key) {
                if (left == null) left = new Node(tree, key, value);
                else left.add(key, value);
            } else {
                if (right == null) right = new Node(tree, key, value);
                else right.add(key, value);
            }
        }

        String find(int key) {
            if (key == this.key) return describe();
            Node next = key < this.key ? left : right;
            return next == null ? tree.name + " has no " + key : next.find(key);
        }

        String describe() { return tree.name + "/" + key + "=" + value; }

        int depth() {
            int l = left == null ? 0 : left.depth();
            int r = right == null ? 0 : right.depth();
            return 1 + Math.max(l, r);
        }
    }

    public static void main(String[] args) {
        Tree birds = new Tree("birds");
        Tree fish = new Tree("fish");
        for (int i = 0; i < 7; i++) {
            birds.add(i * 5 % 7, "b" + i);
            fish.add(i * 3 % 5, "f" + i);
        }
        birds.eachLarge(3);
        System.out.println(birds.find(4) + " " + fish.find(4) + " " + birds.find(9));
        System.out.println(birds.size() + " " + fish.size() + " " + birds.depth() + " " + fish.depth());
        System.out.println(birds.log() + " " + fish.log());
    }
}
