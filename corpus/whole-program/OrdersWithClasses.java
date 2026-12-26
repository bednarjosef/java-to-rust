import java.util.ArrayList;
import java.util.Comparator;
import java.util.List;
import java.util.PriorityQueue;

/** Orders that are classes of their own, one that keeps nothing and one that keeps which way it goes. */
public class OrdersWithClasses {
    static class Leaf {
        final int weight;
        final char letter;

        Leaf(int weight, char letter) {
            this.weight = weight;
            this.letter = letter;
        }
    }

    static class ByWeight implements Comparator<Leaf> {
        @Override
        public int compare(Leaf x, Leaf y) {
            return Integer.compare(x.weight, y.weight);
        }
    }

    static class ByLetter implements Comparator<Leaf> {
        private final boolean backwards;

        ByLetter(boolean backwards) {
            this.backwards = backwards;
        }

        @Override
        public int compare(Leaf x, Leaf y) {
            return backwards ? y.letter - x.letter : x.letter - y.letter;
        }
    }

    static String all(List<Leaf> leaves) {
        StringBuilder out = new StringBuilder();
        for (Leaf leaf : leaves) {
            out.append(leaf.letter).append(leaf.weight).append(' ');
        }
        return out.toString().trim();
    }

    public static void main(String[] args) {
        PriorityQueue<Leaf> queue = new PriorityQueue<>(4, new ByWeight());
        queue.add(new Leaf(5, 'x'));
        queue.add(new Leaf(1, 'c'));
        queue.add(new Leaf(3, 'a'));
        while (queue.size() > 1) {
            Leaf first = queue.poll();
            Leaf second = queue.poll();
            System.out.println(first.letter + " and " + second.letter);
            queue.add(new Leaf(first.weight + second.weight, '-'));
        }
        System.out.println(queue.poll().weight);
        List<Leaf> leaves = new ArrayList<>(List.of(new Leaf(2, 'm'), new Leaf(9, 'b'), new Leaf(4, 'z')));
        leaves.sort(new ByLetter(args.length > 0));
        System.out.println(all(leaves));
        leaves.sort(new ByLetter(args.length == 0));
        System.out.println(all(leaves));
        leaves.sort(new ByWeight());
        System.out.println(all(leaves));
        System.out.println(new ByWeight().compare(leaves.get(0), leaves.get(1)));
    }
}
