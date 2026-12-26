import java.util.Collections;
import java.util.IdentityHashMap;
import java.util.List;
import java.util.Map;
import java.util.Set;

/** A map that finds objects by which they are, though they have an equality of their own. */
public class IdentityHeights {
    static final class Tree {
        String label;
        Tree[] parts;

        Tree(String label, Tree... parts) {
            this.label = label;
            this.parts = parts;
        }

        @Override
        public boolean equals(Object o) {
            if (!(o instanceof Tree)) {
                return false;
            }
            Tree other = (Tree) o;
            if (!label.equals(other.label) || parts.length != other.parts.length) {
                return false;
            }
            for (int i = 0; i < parts.length; i++) {
                if (!parts[i].equals(other.parts[i])) {
                    return false;
                }
            }
            return true;
        }

        @Override
        public int hashCode() {
            return label.hashCode() + parts.length;
        }
    }

    private final Map<Tree, Integer> heights = new IdentityHashMap<>();
    private int asked;

    int height(Tree tree) {
        Integer known = heights.get(tree);
        if (known != null) {
            return known;
        }
        asked++;
        int height = 1;
        for (Tree part : tree.parts) {
            height = Math.max(height, 1 + height(part));
        }
        heights.put(tree, height);
        return height;
    }

    public static void main(String[] args) {
        Tree leaf = new Tree("x");
        Tree same = new Tree("x");
        Tree sum = new Tree("+", leaf, new Tree("*", leaf, same));
        IdentityHeights all = new IdentityHeights();
        System.out.println(all.height(sum) + " " + all.asked + " " + all.heights.size());
        System.out.println(leaf.equals(same) + " " + (leaf == sum.parts[0]) + " " + all.heights.containsKey(new Tree("x")));
        leaf.label = "y";
        System.out.println(all.heights.get(leaf) + " " + all.heights.get(same) + " " + sum.parts[1].parts[0].label + " " + leaf.equals(same));
        all.heights.remove(same);
        System.out.println(all.heights.containsKey(same) + " " + all.heights.containsKey(leaf));

        Set<Tree> seen = Collections.newSetFromMap(new IdentityHashMap<>());
        for (Tree tree : List.of(leaf, same, sum, leaf)) {
            if (!seen.add(tree)) {
                System.out.println("again: " + tree.label);
            }
        }
        System.out.println(seen.size());
    }
}
