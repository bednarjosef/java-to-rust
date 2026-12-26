import java.util.ArrayList;
import java.util.List;

/** Parts of a drawing are asked for what only some of them have, within larger expressions. */
public class CastsInTests {
    static class Part {
        final String name;
        Part next;

        Part(String name) {
            this.name = name;
        }

        boolean is(String kind) {
            return name.equals(kind);
        }
    }

    static class Circle extends Part {
        int radius;

        Circle(String name, int radius) {
            super(name);
            this.radius = radius;
        }
    }

    static class Label extends Part {
        final String text;
        Part under;

        Label(String name, String text) {
            super(name);
            this.text = text;
        }
    }

    interface Watcher {
        void seen(Part part);
    }

    static class Drawing {
        final List<Part> parts = new ArrayList<>();
        int wide;

        boolean isWide(Part part) {
            return part.is("circle") && ((Circle) part).radius > 10;
        }

        boolean isNamed(Part part) {
            return part.is("label") && ((Label) part).text.length() > 2 && ((Label) part).under != null;
        }

        int size(Part part) {
            return part.is("circle") ? ((Circle) part).radius : 1;
        }

        void look(Watcher watcher) {
            for (Part part : parts) {
                if (isWide(part)) {
                    wide++;
                }
                watcher.seen(part);
            }
        }
    }

    static String tried(Drawing drawing, Watcher watcher) {
        try {
            drawing.look(watcher);
            return "all seen, " + drawing.wide + " wide";
        } catch (ClassCastException e) {
            return "of another class, after " + drawing.wide + " wide";
        } catch (RuntimeException e) {
            return "stopped by " + e.getMessage();
        }
    }

    public static void main(String[] args) {
        Drawing drawing = new Drawing();
        Circle big = new Circle("circle", 20);
        Label label = new Label("label", "a sun");
        label.under = big;
        big.next = label;
        drawing.parts.add(big);
        drawing.parts.add(new Circle("circle", 3));
        drawing.parts.add(label);
        int[] total = {0};
        Watcher adds = part -> {
            total[0] += drawing.size(part);
            if (drawing.isNamed(part)) {
                part.next = big;
            }
        };
        System.out.println(tried(drawing, adds) + ", " + total[0]);
        System.out.println(big.next.next.name);
        System.out.println(tried(drawing, part -> {
            if (part.is("label")) {
                throw new IllegalStateException(part.name);
            }
        }));
        // One that says that it is a circle and is none.
        drawing.parts.add(new Label("circle", "round"));
        System.out.println(tried(drawing, adds) + ", " + total[0]);
        drawing.parts.remove(3);
        drawing.parts.add(new Part("label"));
        System.out.println(tried(drawing, adds) + ", " + total[0]);
    }
}
