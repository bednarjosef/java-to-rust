import java.util.ArrayList;
import java.util.Iterator;
import java.util.List;
import java.util.NoSuchElementException;
import java.util.Spliterator;
import java.util.Spliterators;
import java.util.function.Predicate;
import java.util.stream.Collectors;
import java.util.stream.Stream;
import java.util.stream.StreamSupport;

/** Streams of what iterators of the program give, which variables keep and methods take. */
public class StreamsOfIterators {
    static class Tree {
        final String name;
        final List<Tree> parts = new ArrayList<>();
        Tree above;
        int looks;

        Tree(String name, Tree... parts) {
            this.name = name;
            for (Tree part : parts) {
                part.above = this;
                this.parts.add(part);
            }
        }

        Stream<Tree> stream() {
            return StreamSupport.stream(Spliterators.spliteratorUnknownSize(new Walk(this), Spliterator.ORDERED), false);
        }

        Stream<Tree> ends() {
            return stream().filter(t -> t.parts.isEmpty());
        }

        int place() {
            return above.parts.indexOf(this);
        }
    }

    /** All that is in a tree, from the top on. */
    static class Walk implements Iterator<Tree> {
        private final Tree root;
        private Tree next;

        Walk(Tree root) {
            this.root = root;
            next = root;
        }

        @Override
        public boolean hasNext() {
            return next != null;
        }

        @Override
        public Tree next() {
            if (next == null) {
                throw new NoSuchElementException();
            }
            Tree now = next;
            now.looks++;
            next = after(now);
            return now;
        }

        private Tree after(Tree tree) {
            if (!tree.parts.isEmpty()) {
                return tree.parts.get(0);
            }
            while (tree != root) {
                int place = tree.place() + 1;
                if (place < tree.above.parts.size()) {
                    return tree.above.parts.get(place);
                }
                tree = tree.above;
            }
            return null;
        }
    }

    static List<Tree> collect(Tree root, boolean ends, Predicate<Tree> test) {
        Stream<Tree> stream = ends ? root.ends() : root.stream();
        return stream.filter(test).collect(Collectors.toList());
    }

    static String names(Stream<Tree> trees) {
        StringBuilder out = new StringBuilder();
        trees.map(t -> t.name).forEach(out::append);
        return out.toString();
    }

    public static void main(String[] args) {
        Tree d = new Tree("d", new Tree("e"), new Tree("f"));
        Tree root = new Tree("a", new Tree("b", new Tree("c")), d, new Tree("g"));
        System.out.println(names(root.stream()) + " " + names(d.stream()) + " " + names(root.ends()));
        System.out.println(names(collect(root, true, t -> !t.name.equals("e")).stream()));
        System.out.println(names(collect(root, false, t -> t.parts.size() == 1).stream()));
        Stream<Tree> some = d.stream();
        if (root.parts.size() > 2) {
            some = some.filter(t -> t.above == d);
        }
        System.out.println(some.count() + " " + root.looks + " " + d.looks);
    }
}
