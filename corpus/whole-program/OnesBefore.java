import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

public class OnesBefore {
    static class Node {
        Node parent;
        final List<Node> parts = new ArrayList<>();
        final String name;
        int index;

        Node(String name) {
            this.name = name;
        }

        Node put(Node part) {
            part.parent = this;
            part.index = parts.size();
            parts.add(part);
            return this;
        }

        Node before() {
            if (parent == null) {
                return null;
            }
            return index > 0 ? parent.parts.get(index - 1) : null;
        }

        Node elementBefore() {
            Node prev = this;
            while ((prev = prev.before()) != null) {
                if (prev instanceof Element) {
                    return prev;
                }
            }
            return null;
        }
    }

    static class Element extends Node {
        Element(String name) {
            super(name);
        }
    }

    abstract static class Test {
        boolean wants;
        abstract boolean matches(Node node);
    }

    static class Named extends Test {
        final String name;

        Named(String name) {
            this.name = name;
            wants = name.startsWith("#");
        }

        @Override
        boolean matches(Node node) {
            return node.name.equals(name);
        }
    }

    abstract static class Around extends Test {
        final Test inner;
        final Map<Node, Boolean> known = new HashMap<>();

        Around(Test inner) {
            this.inner = inner;
            this.wants = inner.wants;
        }

        boolean remembered(Node node) {
            Boolean was = known.get(node);
            if (was == null) {
                if (known.size() > 40) throw new IllegalStateException("too much for " + node.name);
                was = inner.matches(node);
                known.put(node, was);
            }
            return was;
        }
    }

    static class After extends Around {
        After(Test inner) {
            super(inner);
        }

        @Override
        boolean matches(Node node) {
            if (node.parent == null) return false;
            Node prev = wants ? node.before() : node.elementBefore();
            return prev != null && remembered(prev);
        }
    }

    static class Within extends Around {
        Within(Test inner) {
            super(inner);
        }

        @Override
        boolean matches(Node node) {
            return node.parent != null && remembered(node.parent);
        }
    }

    public static void main(String[] args) {
        Node row = new Element("row");
        Node text = new Node("#text");
        Node a = new Element("a");
        Node b = new Element("b");
        row.put(a).put(text).put(b).put(new Element("c"));
        List<Test> tests = List.of(new After(new Named("a")), new After(new Named("#text")), new Within(new Named("row")), new Named("b"));
        for (Test test : tests) {
            StringBuilder out = new StringBuilder();
            for (Node part : row.parts) {
                if (test.matches(part)) {
                    out.append(part.name).append(' ');
                }
            }
            System.out.println(out + "" + test.matches(b) + " " + test.matches(row));
        }
        try {
            for (int i = 0; i < 50; i++) {
                Node next = new Element("n" + i);
                row.put(next);
                tests.get(0).matches(next);
            }
        } catch (IllegalStateException e) {
            System.out.println(e.getMessage());
        }
    }
}
