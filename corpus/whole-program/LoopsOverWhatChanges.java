import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import java.util.TreeMap;

/** Loops over parts of an object whose body changes other parts of it, and `forEach` that leaves early. */
public class LoopsOverWhatChanges {
    static class Node {
        final String name;
        final List<String> next = new ArrayList<>();
        int depth = -1;

        Node(String name) {
            this.name = name;
        }
    }

    private final Map<String, Node> nodes = new TreeMap<>();
    private final Map<Integer, List<String>> byDepth = new TreeMap<>();
    private final List<List<Integer>> tree = new ArrayList<>();
    private final int[] size = new int[7];
    private int visits;

    void link(String from, String... to) {
        Node node = nodes.computeIfAbsent(from, Node::new);
        for (String t : to) {
            node.next.add(t);
            nodes.computeIfAbsent(t, Node::new);
        }
    }

    void visit(String name, int depth) {
        nodes.get(name).depth = depth;
        visits++;
        for (String next : nodes.get(name).next) {
            if (nodes.get(next).depth < 0) {
                visit(next, depth + 1);
            }
        }
    }

    void visitAll() {
        nodes.forEach((name, node) -> {
            if (node.depth >= 0) {
                return;
            }
            visit(name, 0);
        });
        nodes.values().forEach(node -> {
            for (int d = 0; d < 3; d++) {
                if (node.depth == d) {
                    byDepth.computeIfAbsent(d, k -> new ArrayList<>()).add(node.name);
                    return;
                }
            }
            System.out.println(node.name + " is deep");
        });
    }

    void plant(int n) {
        for (int i = 0; i < n; i++) {
            tree.add(new ArrayList<>());
        }
        for (int i = 1; i < n; i++) {
            tree.get((i - 1) / 2).add(i);
            tree.get(i).add((i - 1) / 2);
        }
    }

    int measure(int node, int parent) {
        size[node] = 1;
        for (int child : tree.get(node)) {
            if (child != parent) {
                size[node] += measure(child, node);
            }
        }
        return size[node];
    }

    public static void main(String[] args) {
        LoopsOverWhatChanges graph = new LoopsOverWhatChanges();
        graph.link("a", "b", "c");
        graph.link("b", "d");
        graph.link("d", "e", "a");
        graph.link("f", "f");
        graph.visitAll();
        System.out.println(graph.visits + " " + graph.byDepth);
        graph.plant(7);
        System.out.println(graph.measure(0, -1) + " " + java.util.Arrays.toString(graph.size));
    }
}
