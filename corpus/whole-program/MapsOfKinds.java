import java.util.*;

/** Maps of definitions, one for each kind of what they define, found by that kind. */
public class MapsOfKinds {
    static class Defined<D> {
        private final Class<D> type;
        private final Map<String, D> all = new LinkedHashMap<>();

        Defined(Class<D> type) {
            this.type = type;
        }

        Class<D> type() {
            return type;
        }

        void addAll(Defined<D> that) {
            for (var entry : that.all.entrySet()) all.putIfAbsent(entry.getKey(), entry.getValue());
        }

        D putIfAbsent(String label, D definition) {
            return all.putIfAbsent(label.toLowerCase(), definition);
        }

        D get(String label) {
            return all.get(label.toLowerCase());
        }
    }

    abstract static class Node {
        Node next;

        abstract String said();
    }

    static class Text extends Node {
        @Override
        String said() {
            return "text" + (next == null ? "" : " " + next.said());
        }
    }

    static class Link extends Node {
        final String to;

        Link(String to) {
            this.to = to;
        }

        @Override
        String said() {
            return to;
        }
    }

    static class Definitions {
        private final Map<Class<?>, Defined<?>> byType = new HashMap<>();

        <D> void add(Defined<D> defined) {
            var there = map(defined.type());
            if (there == null) {
                byType.put(defined.type(), defined);
            } else {
                there.addAll(defined);
            }
        }

        <V> V get(Class<V> type, String label) {
            var map = map(type);
            return map == null ? null : map.get(label);
        }

        @SuppressWarnings("unchecked")
        private <V> Defined<V> map(Class<V> type) {
            return (Defined<V>) byType.get(type);
        }
    }

    interface Block {
        default List<Defined<?>> definitions() {
            return List.of();
        }
    }

    static class Paragraph implements Block {
        private final List<Link> links = new ArrayList<>();
        private final List<String> labels = new ArrayList<>();

        void link(String label, String to) {
            labels.add(label);
            links.add(new Link(to));
        }

        @Override
        public List<Defined<?>> definitions() {
            var map = new Defined<>(Link.class);
            for (int i = 0; i < links.size(); i++) map.putIfAbsent(labels.get(i), links.get(i));
            return List.of(map);
        }
    }

    static class Rule implements Block {}

    public static void main(String[] args) {
        Definitions definitions = new Definitions();
        Paragraph first = new Paragraph();
        first.link("Home", "/");
        first.link("home", "/twice");
        Paragraph second = new Paragraph();
        second.link("HOME", "/late");
        second.link("Help", "/help");
        for (Block b : List.of(first, new Rule(), second)) {
            for (Defined<?> d : b.definitions()) definitions.add(d);
        }
        Text text = new Text();
        text.next = new Text();
        System.out.println(text.said());
        for (String label : List.of("home", "help", "none")) {
            Link link = definitions.get(Link.class, label);
            System.out.println(label + " " + (link == null ? "nowhere" : link.said()));
        }
    }
}
