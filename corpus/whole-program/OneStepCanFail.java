import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

/** Blocks in which one step can fail, or several, and what is done about it. */
public class OneStepCanFail {
    static class Refused extends Exception {
        final int code;

        Refused(String message, int code) {
            super(message);
            this.code = code;
        }
    }

    static final Map<String, Integer> STOCK = new HashMap<>(Map.of("nut", 40, "bolt", 3));

    static int taken(String what, int count) throws Refused {
        Integer there = STOCK.get(what);
        if (there == null) {
            throw new Refused("there is no " + what, 404);
        }
        if (there < count) {
            throw new Refused("only " + there + " of " + what, 409);
        }
        STOCK.put(what, there - count);
        return there - count;
    }

    static void show(String what, int count) {
        try {
            System.out.println(what + ": " + taken(what, count) + " left");
        } catch (Refused e) {
            System.out.println(e.getMessage() + " (" + e.code + ")");
        }
    }

    static String told(String what) {
        try {
            int left = taken(what, 1);
            String word = left == 1 ? "one is" : left + " are";
            return word + " left";
        } catch (Refused e) {
            return "refused: " + e.getMessage();
        }
    }

    static int failures;

    static List<Integer> numbers(String... texts) {
        List<Integer> numbers = new ArrayList<>();
        for (String text : texts) {
            try {
                int number = Integer.parseInt(text);
                numbers.add(number * number);
            } catch (NumberFormatException e) {
                failures++;
            }
        }
        return numbers;
    }

    /** What was said before the failure is said. */
    static void two(String first, String second) {
        try {
            System.out.println(first + " " + taken(first, 1));
            System.out.println(second + " " + taken(second, 1));
        } catch (Refused e) {
            System.out.println("then " + e.getMessage());
        }
    }

    static Integer minutes(String text) {
        try {
            String[] parts = text.split(":");
            if (parts.length != 2) {
                return null;
            }
            int hours = Integer.parseInt(parts[0]);
            return hours * 60 + Integer.parseInt(parts[1]);
        } catch (NumberFormatException e) {
            return null;
        }
    }

    public static void main(String[] args) {
        show("nut", 15);
        show("nut", 30);
        show("gear", 1);
        System.out.println(told("bolt") + ", " + told("bolt") + ", " + told("screw"));
        System.out.println(numbers("3", "x", "-4", "") + " and " + failures + " failures");
        two("bolt", "bolt");
        two("nut", "nut");
        System.out.println(minutes("2:05") + " " + minutes("2") + " " + minutes("a:b") + " " + minutes("10:3x"));
    }
}
