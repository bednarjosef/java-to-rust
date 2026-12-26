import java.util.ArrayList;
import java.util.Collection;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Set;

public class GivenEitherWay {
    enum Kind {
        BOUND,
        STUCK
    }

    abstract static class Node {
        final String name;

        Node(String name) {
            this.name = name;
        }

        abstract Collection<? extends Node> after(Kind kind);

        abstract Iterable<? extends Node> all();
    }

    static class Task extends Node {
        Set<Task> deps = new LinkedHashSet<>();

        Task(String name) {
            super(name);
        }

        @Override
        Collection<? extends Node> after(Kind kind) {
            if (kind == Kind.BOUND) {
                return deps;
            } else {
                throw new IllegalStateException();
            }
        }

        @Override
        Iterable<? extends Node> all() {
            return deps;
        }

        void add(Set<Task> more) {
            for (Task t : more) {
                deps.add(t);
            }
        }

        void merge(Task other) {
            add(other.deps);
            deps.remove(this);
        }
    }

    static class Step extends Node {
        final Step next;

        Step(String name, Step next) {
            super(name);
            this.next = next;
        }

        @Override
        Collection<? extends Node> after(Kind kind) {
            List<Step> found = new ArrayList<>();
            if (next != null) {
                found.add(next);
            }
            return found;
        }

        @Override
        Iterable<? extends Node> all() {
            return after(Kind.BOUND);
        }
    }

    static int depth(Node node, List<String> seen) {
        int most = 0;
        seen.add(node.name);
        for (Node n : node.after(Kind.BOUND)) {
            most = Math.max(most, depth(n, seen));
        }
        for (Node n : node.all()) {
            seen.add("(" + n.name + ")");
        }
        return most + 1;
    }

    public static void main(String[] args) {
        Task a = new Task("a");
        Task b = new Task("b");
        Task c = new Task("c");
        a.add(Set.of(b));
        b.add(Set.of(c));
        a.merge(b);
        Step last = new Step("last", null);
        Step first = new Step("first", last);
        List<String> seen = new ArrayList<>();
        System.out.println(depth(a, seen) + " " + depth(first, seen));
        System.out.println(seen);
        try {
            a.after(Kind.STUCK);
        } catch (IllegalStateException e) {
            System.out.println("not that kind");
        }
    }
}
