import java.util.ArrayList;
import java.util.List;

/** Objects that are made in one statement and get what they have in the next ones, while others look. */
public class MadeAndThenGiven {
    static class Registry {
        private int count;
        private final List<Entry> entries = new ArrayList<>();

        int next() {
            return ++count;
        }
    }

    /** Puts itself among the others. */
    static class Entry {
        final int index;
        String name;
        Entry parent;

        Entry(List<Entry> all) {
            index = all.size();
            all.add(this);
        }
    }

    /** Remembers how many there were when it was made. */
    static class Mark {
        final int seen;
        int number;
        String title;

        Mark(Registry registry) {
            seen = registry.count;
        }
    }

    /** Only keeps the registry. */
    static class Handle {
        final Registry registry;
        int number;
        String title;

        Handle(Registry registry) {
            this.registry = registry;
        }
    }

    static class Card {
        final String name;
        final List<String> tags;
        final int cost;

        Card(String name, List<String> tags, int cost) {
            this.name = name;
            this.tags = new ArrayList<>(tags);
            this.cost = cost;
        }

        @Override
        public String toString() {
            return name + tags + cost;
        }
    }

    static class CardBuilder {
        String name;
        List<String> tags = new ArrayList<>();
        int cost = 1;

        CardBuilder(String name) {
            this.name = name;
        }

        Card build() {
            return new Card(name, tags, cost);
        }
    }

    static Card card(String name, List<String> tags, boolean dear) {
        CardBuilder b = new CardBuilder(name);
        b.tags = tags;
        if (dear) {
            b.cost = 9;
        }
        return b.build();
    }

    static void entries() {
        Registry r = new Registry();
        Entry first = new Entry(r.entries);
        System.out.println(r.entries.size() + " " + r.entries.get(0).name);
        first.name = "first";
        Entry second = new Entry(r.entries);
        System.out.println(r.entries.size());
        second.name = "second";
        second.parent = first;
        for (Entry e : r.entries) {
            System.out.println(e.index + " " + e.name + (e.parent == null ? "" : " of " + e.parent.name));
        }
    }

    static void marks() {
        Registry r = new Registry();
        Mark a = new Mark(r);
        a.number = r.next();
        a.title = "a";
        Mark b = new Mark(r);
        r.count += 10;
        b.number = 5;
        b.title = "b";
        System.out.println(a.seen + " " + a.number + a.title + " " + b.seen + " " + b.number + b.title);
        Handle h = new Handle(r);
        r.count++;
        h.number = r.next();
        h.title = "h" + r.next();
        System.out.println(h.number + " " + h.title + " " + h.registry.count);
    }

    static void cards() {
        List<String> tags = new ArrayList<>(List.of("fast"));
        Card ann = card("ann", tags, true);
        tags.add("red");
        Card bob = card("bob", tags, false);
        tags.clear();
        ann.tags.add("own");
        System.out.println(ann + " " + bob + " " + tags);
    }

    public static void main(String[] args) {
        entries();
        marks();
        cards();
        entries();
        marks();
        cards();
    }
}
