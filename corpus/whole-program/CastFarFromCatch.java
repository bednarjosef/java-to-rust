import java.util.ArrayList;
import java.util.List;

public class CastFarFromCatch {
    abstract static class Tree {
        int line;

        abstract int size();
    }

    static class Leaf extends Tree {
        String text;

        Leaf(String text) {
            this.text = text;
        }

        @Override
        int size() {
            return text.length();
        }
    }

    static class Branch extends Tree {
        final List<Tree> parts = new ArrayList<>();

        @Override
        int size() {
            int n = 0;
            for (Tree t : parts) {
                n += t.size();
            }
            return n;
        }
    }

    static Tree first(Tree t) {
        return ((Branch) t).parts.get(0);
    }

    static String text(Tree t) {
        return ((Leaf) first(t)).text + t.line + ((Leaf) (t.line > 5 ? t : first(t))).text;
    }

    static boolean wide(Tree t) {
        return t.line > 2 && ((Branch) t).parts.size() > 1 || t.line == 1 && ((Leaf) t).text.isEmpty();
    }

    static Leaf leaf(Tree t) {
        return (Leaf) t;
    }

    static String tried(Tree t) {
        try {
            return "leaf " + leaf(t).text;
        } catch (ClassCastException e) {
            return "no leaf";
        }
    }

    public static void main(String[] args) {
        Branch root = new Branch();
        root.line = 3;
        root.parts.add(new Leaf("ab"));
        root.parts.add(new Branch());
        root.parts.add(new Leaf("c"));
        System.out.println(text(root) + " " + root.size() + " " + ((Leaf) root.parts.get(2)).text.length());
        System.out.println(wide(root) + " " + wide(root.parts.get(1)) + " " + tried(root) + ", " + tried(root.parts.get(0)));
        ((Branch) root.parts.get(1)).parts.add(root.parts.get(0));
        System.out.println(root.size() + " " + ((Branch) root.parts.get(1)).parts.size());
    }
}
