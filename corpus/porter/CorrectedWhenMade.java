import java.util.*;

/** One world, made once with plain values that its constructor corrects. */
public class CorrectedWhenMade {
    static class Registry {
        private final int limit;
        private final List<String> names;
        private final List<String> log = new ArrayList<>();
        private String title;
        private final int half;
        private int count;

        Registry(int limit, List<String> names, String title) {
            this.half = limit / 2;
            if (limit < 4) {
                limit = 4;
            }
            this.limit = limit;
            this.names = names;
            title = title.trim();
            this.title = title;
            names.add("first");
            log.add("made " + names.size());
            log.add("made " + this.names.size());
        }

        boolean add(String name) {
            if (names.size() >= limit) {
                log.add("full: " + name);
                return false;
            }
            names.add(name);
            count++;
            return true;
        }

        void rename(String to) {
            log.add(title + " to " + to);
            title = to;
        }

        void report() {
            System.out.println(title + ": " + names + " of " + limit + "/" + half + ", " + count + " added");
            for (String line : log) {
                System.out.println("  " + line);
            }
        }
    }

    static class Visitor {
        private final Registry registry;
        private final String name;

        Visitor(Registry registry, String name) {
            this.registry = registry;
            this.name = name;
        }

        void visit() {
            for (int i = 0; i < 2; i++) {
                if (!registry.add(name + i)) {
                    System.out.println(name + " is refused");
                }
            }
        }
    }

    public static void main(String[] args) {
        Registry registry = new Registry(2, new ArrayList<>(), "  guests ");
        List<Visitor> visitors = new ArrayList<>();
        for (String n : new String[] {"ann", "bob", "cid"}) {
            visitors.add(new Visitor(registry, n));
        }
        for (Visitor v : visitors) {
            v.visit();
        }
        registry.report();
        registry.rename("people");
        registry.report();
    }
}
