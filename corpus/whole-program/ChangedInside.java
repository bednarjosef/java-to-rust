import java.util.ArrayList;
import java.util.List;

/** What a pattern finds inside of an object is changed there. */
public class ChangedInside {
    sealed interface Part permits Leaf, Pair, Bag {}

    static final class Counter {
        private int count;

        int up(int by) {
            count += by;
            return count;
        }
    }

    record Leaf(Counter counter, String name) implements Part {}

    record Pair(Part left, Part right) implements Part {}

    record Bag(List<Integer> items) implements Part {}

    static int grow(Part part, int by) {
        return switch (part) {
            case Leaf(Counter counter, String name) -> counter.up(by) + name.length();
            case Pair(Part left, Part right) -> grow(left, by) + grow(right, by + 1);
            case Bag(List<Integer> items) -> {
                items.add(by);
                yield items.size();
            }
        };
    }

    static void fill(Part part) {
        if (part instanceof Bag bag) {
            bag.items().add(100);
            bag.items().add(bag.items().get(0) + 1);
        } else if (part instanceof Leaf leaf) {
            leaf.counter().up(1000);
        } else if (part instanceof Pair(Part left, Part right)) {
            fill(right);
            fill(left);
        }
    }

    static String shown(Part part) {
        return switch (part) {
            case Leaf leaf -> leaf.name() + leaf.counter().up(0);
            case Pair pair -> "(" + shown(pair.left()) + " " + shown(pair.right()) + ")";
            case Bag bag -> bag.items().toString();
        };
    }

    static void visit(Object thing) {
        if (thing instanceof Counter counter) {
            counter.up(5);
        } else if (thing instanceof StringBuilder text) {
            text.append('!');
        }
    }

    public static void main(String[] args) {
        Part tree = new Pair(new Leaf(new Counter(), "leaf"),
            new Pair(new Bag(new ArrayList<>(List.of(3))), new Leaf(new Counter(), "last")));
        System.out.println(grow(tree, 1) + " " + shown(tree));
        fill(tree);
        System.out.println(grow(tree, 2) + " " + shown(tree));
        Counter counter = new Counter();
        visit(counter);
        visit(counter);
        StringBuilder text = new StringBuilder("text");
        visit(text);
        visit("nothing");
        System.out.println(counter.up(1) + " " + text);
    }
}
