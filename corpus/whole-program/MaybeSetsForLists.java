import java.util.ArrayList;
import java.util.Collection;
import java.util.Collections;
import java.util.HashMap;
import java.util.LinkedHashMap;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.TreeSet;

public class MaybeSetsForLists {
    interface Policy {
        Set<String> stuck();

        Set<String> open();
    }

    static class Fixed implements Policy {
        public Set<String> stuck() {
            return Collections.emptySet();
        }

        public Set<String> open() {
            return null;
        }
    }

    static class Found implements Policy {
        Set<String> stuck = new LinkedHashSet<>();
        Set<String> open = new LinkedHashSet<>();

        Found(String... names) {
            for (String n : names) {
                (n.length() > 3 ? stuck : open).add(n);
            }
        }

        public Set<String> stuck() {
            return stuck;
        }

        public Set<String> open() {
            return open;
        }
    }

    static class Buffer {
        private final StringBuilder all = new StringBuilder();
        private int count;

        void append(String name) {
            all.append(name).append(';');
            count++;
        }

        void addAll(Collection<String> names) {
            for (String n : names) {
                append(n);
            }
        }

        static Buffer from(Iterable<String> names) {
            Buffer out = new Buffer();
            for (String n : names) {
                out.append(n);
            }
            return out;
        }

        public String toString() {
            return count + ":" + all;
        }
    }

    static abstract class Node {
        final String name;

        Node(String name) {
            this.name = name;
        }

        abstract Collection<Node> next(boolean all);
    }

    static class Many extends Node {
        Set<Node> next = new LinkedHashSet<>();

        Many(String name) {
            super(name);
        }

        Collection<Node> next(boolean all) {
            if (!all) {
                throw new IllegalStateException();
            }
            return next;
        }
    }

    static class One extends Node {
        final Node next;

        One(String name, Node next) {
            super(name);
            this.next = next;
        }

        Collection<Node> next(boolean all) {
            List<Node> out = new ArrayList<>();
            if (next != null) {
                out.add(next);
            }
            return out;
        }
    }

    static class Module {
        final String name;
        final Set<String> exports = new TreeSet<>();
        Map<String, String> seen;
        Set<Module> reads;
        boolean done;

        Module(String name, String... exports) {
            this.name = name;
            Collections.addAll(this.exports, exports);
        }

        void complete(Set<Module> all) {
            done = true;
            Set<Module> others = new LinkedHashSet<>(all);
            others.remove(this);
            see(this, others);
        }
    }

    static void see(Module of, Collection<Module> readable) {
        of.seen = new LinkedHashMap<>();
        of.reads = new LinkedHashSet<>(readable);
        Map<String, Module> first = new HashMap<>();
        for (Module m : readable) {
            for (String e : m.exports) {
                Module before = first.putIfAbsent(e, m);
                of.seen.put(e, before == null ? m.name : before.name + "+");
            }
        }
    }

    static int walk(Node from, List<String> out) {
        int depth = 0;
        for (Node n : new ArrayList<>(from.next(true))) {
            out.add(from.name + n.name);
            depth = Math.max(depth, walk(n, out) + 1);
        }
        return depth;
    }

    public static void main(String[] args) {
        Buffer all = new Buffer();
        List<Policy> policies = new ArrayList<>();
        policies.add(new Fixed());
        policies.add(new Found("ab", "abcd", "xyzzy", "z"));
        for (Policy p : policies) {
            all.addAll(p.stuck());
            try {
                all.addAll(p.open());
            } catch (NullPointerException e) {
                all.append("none");
            }
        }
        List<String> names = new ArrayList<>(List.of("one", "two"));
        all.addAll(names);
        System.out.println(all);
        Found found = new Found("three", "four", "five", "six");
        System.out.println(Buffer.from(found.stuck) + " " + Buffer.from(names));

        Many top = new Many("t");
        One end = new One("e", null);
        One middle = new One("m", end);
        top.next.add(middle);
        top.next.add(end);
        Many root = new Many("r");
        root.next.add(top);
        root.next.add(new One("o", middle));
        List<String> ways = new ArrayList<>();
        System.out.println(walk(root, ways) + " " + ways);

        Set<Module> modules = new LinkedHashSet<>();
        modules.add(new Module("base", "lang", "util"));
        modules.add(new Module("xml", "sax", "util"));
        modules.add(new Module("app"));
        for (Module m : modules) {
            m.complete(modules);
        }
        List<Module> two = new ArrayList<>();
        two.add(new Module("p", "x"));
        two.add(new Module("q", "x", "y"));
        Module last = new Module("last");
        see(last, two);
        for (Module m : modules) {
            System.out.println(m.name + " " + m.seen + " " + m.reads.size() + " " + m.done);
        }
        System.out.println(last.seen + " " + last.reads.size() + " " + last.done);
    }
}
