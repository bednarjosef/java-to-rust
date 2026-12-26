import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

/** Casts of what may be missing, in the middle of an expression, whose failure somebody far away gets. */
public class MaybeOfAnotherClass {
    abstract static class Shape {
        final String name;
        Shape next;

        Shape(String name) {
            this.name = name;
        }
    }

    static class Round extends Shape {
        int radius;

        Round(String name, int radius) {
            super(name);
            this.radius = radius;
        }
    }

    static class Flat extends Shape {
        final List<Shape> corners = new ArrayList<>();

        Flat(String name) {
            super(name);
        }
    }

    static class Drawing {
        final Map<String, Shape> shapes = new HashMap<>();
        Round last;

        void add(Shape s) {
            shapes.put(s.name, s);
        }

        String told(Round round) {
            return round == null ? "nothing round" : round.name + " of " + round.radius;
        }

        String round(String name) {
            return told((Round) shapes.get(name));
        }

        String after(String name) {
            return told((Round) shapes.get(name).next);
        }

        void grow(String name) {
            keep((Round) shapes.get(name), 2);
        }

        private void keep(Round round, int by) {
            if (round != null) {
                round.radius += by;
                last = round;
            }
        }
    }

    static String tried(Drawing d, String name) {
        try {
            d.grow(name);
            return d.round(name) + ", then " + (d.shapes.containsKey(name) ? d.after(name) : "no more");
        } catch (ClassCastException e) {
            return name + " is not round";
        }
    }

    public static void main(String[] args) {
        Drawing d = new Drawing();
        Round sun = new Round("sun", 5);
        Flat field = new Flat("field");
        Round moon = new Round("moon", 1);
        sun.next = moon;
        moon.next = field;
        field.next = sun;
        field.corners.add(sun);
        d.add(sun);
        d.add(field);
        d.add(moon);
        for (String name : List.of("sun", "field", "moon", "star")) {
            System.out.println(tried(d, name));
        }
        System.out.println(d.last.name + " " + d.last.radius + " " + field.corners.get(0).name);
    }
}
