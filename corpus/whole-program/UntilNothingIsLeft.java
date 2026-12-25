import java.util.ArrayDeque;
import java.util.Deque;
import java.util.LinkedList;
import java.util.List;
import java.util.Queue;
import java.util.Stack;

/** Loops that take something out of a queue or a stack until nothing is left in it. */
public class UntilNothingIsLeft {
    static class Tree {
        final int key;
        Tree left;
        Tree right;

        Tree(int key) {
            this.key = key;
        }
    }

    static int[] distances(List<List<Integer>> edges, int from) {
        int[] distances = new int[edges.size()];
        java.util.Arrays.fill(distances, -1);
        distances[from] = 0;
        Queue<Integer> queue = new LinkedList<>();
        queue.add(from);
        while (!queue.isEmpty()) {
            int at = queue.poll();
            for (int to : edges.get(at)) {
                if (distances[to] == -1) {
                    distances[to] = distances[at] + 1;
                    queue.add(to);
                }
            }
        }
        return distances;
    }

    static String reversed(String text) {
        Deque<Character> letters = new ArrayDeque<>();
        for (char c : text.toCharArray()) {
            letters.push(c);
        }
        StringBuilder reversed = new StringBuilder();
        while (!letters.isEmpty()) {
            reversed.append(letters.pop());
        }
        return reversed.toString();
    }

    static void pour(Stack<String> from, Stack<String> to) {
        while (!from.isEmpty()) {
            to.push(from.pop());
        }
    }

    static String byLevel(Tree root) {
        StringBuilder text = new StringBuilder();
        Queue<Tree> trees = new LinkedList<>();
        trees.add(root);
        Tree tree = null;
        while (!trees.isEmpty()) {
            tree = trees.remove();
            text.append(tree.key).append(' ');
            if (tree.left != null) {
                trees.add(tree.left);
            }
            if (tree.right != null) {
                trees.add(tree.right);
            }
        }
        return text + "last " + tree.key;
    }

    /** What is left when it comes to the size before the first one is taken. */
    static String sizes(Deque<Integer> numbers) {
        StringBuilder text = new StringBuilder();
        while (!numbers.isEmpty()) {
            text.append(numbers.size()).append(':').append(numbers.pollLast()).append(' ');
            if (numbers.size() == 2 && numbers.pollFirst() > 1) {
                break;
            }
        }
        return text.toString();
    }

    public static void main(String[] args) {
        System.out.println(java.util.Arrays.toString(
                distances(List.of(List.of(1, 2), List.of(3), List.of(3), List.of(), List.of(0)), 0)));
        System.out.println(reversed("nothing"));
        Stack<String> one = new Stack<>();
        Stack<String> other = new Stack<>();
        one.push("first");
        one.push("second");
        one.push("third");
        pour(one, other);
        System.out.println(one.size() + " " + other);
        Tree root = new Tree(1);
        root.left = new Tree(2);
        root.right = new Tree(3);
        root.left.right = new Tree(4);
        System.out.println(byLevel(root));
        System.out.println(sizes(new ArrayDeque<>(List.of(5, 6, 7, 8))));
    }
}
