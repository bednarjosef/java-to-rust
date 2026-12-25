import java.util.ArrayList;
import java.util.List;

/** Shared objects of several kinds that are equal where what is in them is, also within lists. */
public class EqualByWhatIsIn {
    static abstract class Node {
        boolean isRow() {
            return false;
        }
    }

    static class Leaf extends Node {
        final String text;

        Leaf(String text) {
            this.text = text;
        }

        @Override
        public int hashCode() {
            return text.hashCode();
        }

        @Override
        public boolean equals(Object object) {
            if (this == object) {
                return true;
            }
            if (object == null) {
                return false;
            }
            if (getClass() != object.getClass()) {
                return false;
            }
            Leaf other = (Leaf) object;
            return text.equals(other.text);
        }
    }

    static class Count extends Node {
        int n;

        Count(int n) {
            this.n = n;
        }

        @Override
        public int hashCode() {
            return n;
        }

        @Override
        public boolean equals(Object object) {
            if (object == null || getClass() != object.getClass()) {
                return false;
            }
            return n == ((Count) object).n;
        }
    }

    static class Row extends Node {
        final List<Node> nodes = new ArrayList<>();
        final List<String> names = new ArrayList<>();

        Row add(String name, Node n) {
            names.add(name);
            nodes.add(n);
            return this;
        }

        @Override
        boolean isRow() {
            return true;
        }

        @Override
        public int hashCode() {
            return nodes.hashCode();
        }

        @Override
        public boolean equals(Object object) {
            if (this == object) {
                return true;
            }
            if (object == null || object.getClass() != getClass()) {
                return false;
            }
            Row other = (Row) object;
            return names.equals(other.names) && nodes.equals(other.nodes);
        }
    }

    static Row row(int n) {
        return new Row().add("a", new Count(n)).add("b", new Leaf("x" + n));
    }

    public static void main(String[] args) {
        Row a = row(1);
        Row b = row(1);
        Row c = row(2);
        System.out.println(a.equals(b) + " " + a.equals(c) + " " + a.equals(new Leaf("x")) + " " + a.equals(null));
        Count shared = new Count(7);
        Row p = new Row().add("s", shared).add("r", a);
        Row q = new Row().add("s", shared).add("r", b);
        System.out.println(p.equals(q) + " " + p.nodes.get(0).equals(q.nodes.get(1)));
        System.out.println(p.nodes.contains(new Count(7)) + " " + p.nodes.indexOf(b));
        shared.n++;
        for (Node n : p.nodes) {
            for (Node m : q.nodes) {
                System.out.print(n.equals(m) + (n.isRow() ? "r " : " "));
            }
        }
        System.out.println(p.nodes.equals(q.nodes) + " " + p.nodes.equals(a.nodes));
    }
}
