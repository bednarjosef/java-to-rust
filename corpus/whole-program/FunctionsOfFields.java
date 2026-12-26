import java.util.ArrayList;
import java.util.List;
import java.util.Optional;
import java.util.stream.Stream;

/** Methods of what a field holds, handed to a stream that is made in the same statement. */
public class FunctionsOfFields {
    static class Refs {
        private final List<String> all = new ArrayList<>();

        void add(String s) {
            all.add(s);
        }

        boolean lacks(String s) {
            return !all.contains(s);
        }

        Stream<String> long_(int than) {
            return all.stream().filter(s -> s.length() > than);
        }

        int size() {
            return all.size();
        }
    }

    static class Walk {
        private Refs refs = new Refs();
        private Refs before;
        private int depth;

        private String deeper(String s) {
            depth++;
            return s + depth;
        }

        void visit(String... names) {
            Stream.of(names).map(this::deeper).filter(refs::lacks).forEach(refs::add);
        }

        void nested(String name) {
            before = refs;
            refs = new Refs();
            visit(name, name + name);
            before.long_(2).map(s -> s + "!").forEach(refs::add);
            Refs now = refs;
            refs = before;
            now.long_(1).forEach(refs::add);
        }

        String last(Refs other) {
            other = before == null ? other : before;
            return Optional.of("x").filter(other::lacks).orElse("known");
        }

        @Override
        public String toString() {
            return refs.all + " " + depth;
        }
    }

    public static void main(String[] args) {
        Walk walk = new Walk();
        walk.visit("a", "bc", "def");
        System.out.println(walk);
        walk.nested("n");
        System.out.println(walk + " " + walk.refs.size() + " " + walk.last(new Refs()));
    }
}
