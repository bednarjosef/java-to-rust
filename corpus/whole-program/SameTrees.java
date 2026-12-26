/** Trees that are compared part by part, some of which have nothing at a place. */
public class SameTrees {
    static class Tree {
        final String name;
        final Tree left;
        final Tree right;

        Tree(String name, Tree left, Tree right) {
            this.name = name;
            this.left = left;
            this.right = right;
        }

        @Override
        public boolean equals(Object other) {
            if (!(other instanceof Tree)) {
                return false;
            }
            Tree that = (Tree) other;
            if (!name.equals(that.name)) {
                return false;
            }
            if (left == null || right == null) {
                return left == that.left && right == that.right;
            }
            return left.equals(that.left) && right.equals(that.right);
        }

        @Override
        public int hashCode() {
            return name.hashCode();
        }

        int size() {
            return 1 + (left == null ? 0 : left.size()) + (right == null ? 0 : right.size());
        }
    }

    static Tree full(int depth, String name) {
        if (depth == 0) {
            return new Tree(name, null, null);
        }
        return new Tree(name, full(depth - 1, name + "l"), full(depth - 1, name + "r"));
    }

    public static void main(String[] args) {
        Tree one = full(3, "a");
        Tree other = full(3, "a");
        Tree less = new Tree("a", one.left, null);
        System.out.println(one.equals(other) + " " + one.equals(less) + " " + less.equals(one));
        System.out.println(one.equals(full(2, "a")) + " " + one.left.equals(other.left) + " " + one.left.equals(other.right));
        System.out.println(one.size() + " " + less.size() + " " + one.equals(less.right));
    }
}
