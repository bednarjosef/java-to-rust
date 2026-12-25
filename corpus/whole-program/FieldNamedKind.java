import java.util.*;

/** A field with the name that the kind of an object has in Rust. */
public class FieldNamedKind {
    static abstract class Thing {
        final int kind;
        final String name;
        Thing(int kind, String name) { this.kind = kind; this.name = name; }
        abstract int size();
        int kind() { return kind; }
    }
    static final class Box extends Thing {
        int width = 2;
        Box(int kind) { super(kind, "box"); }
        int size() { return width * width; }
    }
    static final class Line extends Thing {
        final int length;
        Line(int kind, int length) { super(kind, "line"); this.length = length; }
        int size() { return length; }
    }

    public static void main(String[] args) {
        List<Thing> all = new ArrayList<>();
        all.add(new Box(3));
        all.add(new Line(7, 11));
        ((Box) all.get(0)).width = 5;
        for (Thing t : all) System.out.println(t.kind() + " " + t.kind + " " + t.name + " " + t.size());
    }
}
