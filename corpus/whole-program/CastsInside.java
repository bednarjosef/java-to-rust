import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

/** Reads the values of settings, which are of any kind, right where they are needed. */
public class CastsInside {
    interface Shape {
        int size();
    }

    record Box(int side) implements Shape {
        public int size() {
            return side * side;
        }
    }

    static class Line implements Shape {
        final int length;

        Line(int length) {
            this.length = length;
        }

        public int size() {
            return length;
        }
    }

    static class Unused {
        int n = 3;
    }

    private final Map<String, Object> all = new HashMap<>();
    private int asked;

    Object get(String name) {
        asked++;
        return all.get(name);
    }

    boolean isOn(String name) {
        return ((Integer) get(name)).intValue() != 0;
    }

    int size(String name, int times) {
        return times * ((Shape) get(name)).size();
    }

    boolean isShape(String name) {
        return get(name) instanceof Shape;
    }

    String text(String name) {
        return "<" + (String) get(name) + ">";
    }

    Unused unused() {
        return (Unused) get("unused");
    }

    boolean small(String name) {
        return get(name) instanceof Number n && n.intValue() < 10 || get(name) instanceof Box b && b.side() < 10;
    }

    public static void main(String[] args) {
        CastsInside it = new CastsInside();
        it.all.put("on", 1);
        it.all.put("off", 0);
        it.all.put("name", "Ann");
        it.all.put("box", new Box(3));
        it.all.put("line", new Line(40));
        it.all.put("big", 5_000_000_000L);
        System.out.println(it.isOn("on") + " " + it.isOn("off") + " " + it.size("box", 2) + " " + it.size("line", 2));
        List<String> shapes = new ArrayList<>();
        for (String name : List.of("on", "name", "box", "line", "none")) {
            if (it.isShape(name)) {
                shapes.add(name);
            }
        }
        System.out.println(shapes + " " + it.text("name") + it.text("none"));
        System.out.println(it.unused() == null ? "nothing" : "" + it.unused().n);
        System.out.println(it.small("on") + " " + it.small("big") + " " + it.small("box") + " " + it.small("line"));
        try {
            System.out.println(it.text("on"));
        } catch (RuntimeException e) {
            System.out.println("not a text");
        }
        System.out.println(it.asked);
    }
}
