import java.util.ArrayList;
import java.util.List;

/** Fields that methods of the constructor fill, and methods that need their object for one another only. */
public class FilledFromTheStart {
    static class Garden {
        private List<String> beds;
        private int[][] plan;
        private final int width;

        Garden(int width) {
            this.width = width;
            layOut();
        }

        private void layOut() {
            beds = new ArrayList<>();
            plan = new int[width][];
            for (int i = 0; i < width; i++) {
                beds.add("bed " + i);
                plan[i] = new int[i + 1];
                for (int j = 0; j <= i; j++) {
                    plan[i][j] = i * j;
                }
            }
        }

        int sum() {
            int sum = 0;
            for (int[] row : plan) {
                for (int x : row) {
                    sum += x;
                }
            }
            return sum;
        }
    }

    static class Range {
        final int from;
        final int to;
        final Range left;
        final Range right;

        Range(int from, int to, Range left, Range right) {
            this.from = from;
            this.to = to;
            this.left = left;
            this.right = right;
        }
    }

    static class Tree {
        private final Range root;
        private final String name;

        Tree(int size, String name) {
            this.root = grow(0, size);
            this.name = name;
        }

        /** Asks its object for itself and for the other two only. */
        private Range grow(int from, int to) {
            if (single(from, to)) {
                return new Range(from, to, null, null);
            }
            int middle = middle(from, to);
            return new Range(from, to, grow(from, middle), grow(middle, to));
        }

        private boolean single(int from, int to) {
            return to - from < 2 || middle(from, to) == from;
        }

        private int middle(int from, int to) {
            if (from > to) {
                return middle(to, from);
            }
            return from + (to - from) / 2;
        }

        /** These two need the name as well. */
        String show(Range range, int depth) {
            if (range.left == null) {
                return leaf(range, depth);
            }
            return show(range.left, depth + 1) + show(range.right, depth + 1);
        }

        private String leaf(Range range, int depth) {
            return depth > 9 ? show(range, 0) : name + range.from + "/" + depth + " ";
        }
    }

    public static void main(String[] args) {
        Garden garden = new Garden(4);
        System.out.println(garden.beds + " " + garden.sum());
        garden.beds.remove(0);
        System.out.println(garden.beds.size() + " " + new Garden(2).beds);
        Tree tree = new Tree(5, "leaf ");
        System.out.println(tree.show(tree.root, 0));
        System.out.println(new Tree(2, "").show(tree.root.right, 3));
    }
}
