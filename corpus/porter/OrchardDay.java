import java.util.ArrayList;
import java.util.List;

/** What the porter does at the end: names for what closures get, places that are used before they are
 *  counted on, loops that take their list, numbers in base 16, and objects made in another order. */
public class OrchardDay {
    static final int SEED = 0x9E3779B9;
    static final long WIDE = 0xCBF29CE484222325L;
    static final int MASK = 0xFFFF;

    sealed interface Step permits Pick, Rest, Sell {}

    record Pick(int value) implements Step {}

    record Rest(int minutes) implements Step {}

    record Sell(String fruit, int count) implements Step {}

    static class Tree {
        final String fruit;
        final int near;
        int left;

        Tree(int left, int near, String fruit) {
            this.near = near;
            this.left = left;
            this.fruit = fruit;
        }
    }

    static class Crate {
        int size;
        final int[] weights = new int[8];
        int spilled;

        void put(int weight) {
            if (size == weights.length) {
                spilled++;
                return;
            }
            weights[size++] = weight;
        }

        int sum() {
            int sum = 0;
            for (int i = 0; i < size; i++) {
                sum += weights[i];
            }
            return sum;
        }
    }

    final List<Tree> trees = new ArrayList<>();
    final Crate crate = new Crate();
    int minutes;
    int money;

    static int mixed(int x) {
        int h = x * SEED;
        h ^= h >>> 15;
        return h & MASK;
    }

    static long hashed(String text) {
        long hash = WIDE;
        for (int i = 0; i < text.length(); i++) {
            hash ^= text.charAt(i) & 0xFF;
            hash *= 0x100000001B3L;
        }
        return hash;
    }

    static int[] merged(int[] a, int[] b) {
        int[] all = new int[a.length + b.length];
        int i = 0;
        int j = 0;
        for (int k = 0; k < all.length; k++) {
            if (j == b.length || i < a.length && a[i] <= b[j]) {
                all[k] = a[i++];
            } else {
                all[k] = b[j++];
            }
        }
        return all;
    }

    void run(Step step) {
        if (step instanceof Pick pick) {
            for (Tree tree : trees) {
                if (tree.near < 3 && tree.left > 0) {
                    int taken = Math.min(tree.left, pick.value());
                    tree.left -= taken;
                    crate.put(taken * 10 + tree.near);
                }
            }
            minutes += 5;
        } else if (step instanceof Rest rest) {
            minutes += rest.minutes();
        } else if (step instanceof Sell sell) {
            boolean there = trees.stream().anyMatch(t -> t.fruit.equals(sell.fruit()));
            money += there ? sell.count() * 3 : 0;
        }
    }

    public static void main(String[] args) {
        OrchardDay day = new OrchardDay();
        String[] fruits = {"apple", "pear", "plum", "quince"};
        for (String fruit : fruits) {
            day.trees.add(new Tree(fruit.length() * 2, day.trees.size(), fruit));
        }

        Step[] steps = {new Pick(4), new Rest(20), new Pick(3), new Sell("plum", 7), new Sell("fig", 9), new Pick(1)};
        for (Step step : steps) {
            day.run(step);
        }
        System.out.println("after " + day.minutes + " minutes: " + day.money + ", " + day.crate.size + " in the crate");
        System.out.println("weight " + day.crate.sum() + ", spilled " + day.crate.spilled);
        long empty = day.trees.stream().filter(t -> t.left == 0).count();
        System.out.println(empty + " trees are empty");

        for (int x : new int[] {1, 2, 77}) {
            System.out.println(x + " mixes to " + mixed(x));
        }
        for (String word : List.of("bud", "blossom")) {
            System.out.println(word + " is " + hashed(word));
        }
        StringBuilder line = new StringBuilder();
        for (int n : merged(new int[] {1, 4, 9}, new int[] {2, 3, 10, 11})) {
            line.append(n).append(' ');
        }
        System.out.println(line.toString().trim());
    }
}
