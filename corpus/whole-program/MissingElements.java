import java.util.*;

public class MissingElements {
    interface Shape {
    }

    record Box(String name, int w) implements Shape {
    }

    record Dot() implements Shape {
    }

    static String name(Shape s) {
        return switch (s) {
            case null -> "nothing";
            case Box b when b.w() > 3 -> b.name();
            case Box b -> "small " + b.name();
            default -> "a dot";
        };
    }

    public static void main(String[] args) {
        List<Shape> all = new ArrayList<>();
        all.add(new Box("x" + args.length, 4));
        all.add(null);
        all.add(new Dot());
        Shape[] more = {new Box("y", 2), null};
        for (Shape s : all) {
            System.out.println(name(s));
            switch (s) {
                case null -> System.out.println("null");
                case Box b -> System.out.println(b.w());
                case Dot d -> System.out.println("dot");
                default -> System.out.println("?");
            }
        }
        for (Shape s : more) {
            if (s instanceof Box b) {
                System.out.println(b.name() + b.w());
            }
            switch (s) {
                case null -> System.out.println("null");
                case Box(String n, int w) when w > 1 -> System.out.println(n);
                default -> System.out.println("?");
            }
        }
        String[] texts = {"a", null, "b"};
        for (String t : texts) {
            switch (t) {
                case null -> System.out.println("none");
                case "a" -> System.out.println("first");
                case String u when u.length() > 1 -> System.out.println("long");
                case String u -> System.out.println("other " + u);
            }
        }
    }
}
