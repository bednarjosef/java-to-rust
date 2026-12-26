import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.NoSuchElementException;

/** Catches everything, and then asks what it was: also for failures that no code here throws itself. */
public class KindsOfFailures {
    static class Refused extends RuntimeException {
        final int code;

        Refused(int code) {
            super("refused " + code);
            this.code = code;
        }
    }

    private static final Map<String, Integer> STOCK = new HashMap<>();

    static String look(String key) {
        try {
            return STOCK.get(key).toString();
        } catch (Exception e) {
            return "no " + key + " " + (e instanceof NullPointerException) + " " + (e instanceof RuntimeException);
        }
    }

    static String part(String[] parts, int i) {
        try {
            if (i < 0) {
                throw new Refused(i);
            }
            return parts[i].trim() + Integer.parseInt(parts[i + 1]);
        } catch (RuntimeException e) {
            if (e instanceof NullPointerException) {
                return "null";
            }
            if (e instanceof Refused r) {
                return r.getMessage() + " " + (r.code + 1);
            }
            return e instanceof NumberFormatException ? "no number" : "none";
        }
    }

    static String named(Exception e) {
        if (e instanceof ArithmeticException) {
            return "arithmetic";
        }
        if (e instanceof IllegalArgumentException || e instanceof NoSuchElementException) {
            return "argument or element";
        }
        return e instanceof Refused ? "refused" : "other";
    }

    static String kind(int which, List<Integer> none) {
        try {
            switch (which) {
                case 0 -> System.out.println(1 / none.size());
                case 1 -> System.out.println(none.iterator().next());
                case 2 -> System.out.println(Integer.parseInt("x" + none.size()));
                case 3 -> throw new Refused(which);
                case 4 -> System.out.println(none.get(which));
                default -> System.out.println("nothing");
            }
            return "fine";
        } catch (Exception e) {
            return named(e);
        }
    }

    public static void main(String[] args) {
        STOCK.put("bolt", 12);
        System.out.println(look("bolt") + ", " + look("nut"));
        String[] parts = {" x ", "7", null, "q"};
        for (int i = -1; i < parts.length; i++) {
            System.out.print(part(parts, i) + (i < parts.length - 1 ? ", " : "\n"));
        }
        for (int i = 0; i < 6; i++) {
            System.out.println(kind(i, List.of()));
        }
    }
}
