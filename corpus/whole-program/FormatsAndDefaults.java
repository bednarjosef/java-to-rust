import java.util.*;

// Values in a format by their number, in other bases and with widths; what an object without a
// `hashCode` of its own says; a class whose static code only fills its tables.
public class FormatsAndDefaults {
    static class Plain {
        int n = 3;
    }

    static class Config {
        static final Map<String, Integer> LIMITS = new HashMap<>();
        static int loaded;

        static {
            LIMITS.put("a", 1);
            LIMITS.put("b", 2);
            loaded = LIMITS.size();
        }

        static int limit(String k) {
            return LIMITS.getOrDefault(k, -1);
        }
    }

    public static void main(String[] args) {
        Plain p = new Plain();
        System.out.println((p.hashCode() == p.hashCode()) + " " + (System.identityHashCode(p) == p.hashCode()));
        System.out.println(Config.limit("b") + " " + Config.loaded);
        System.out.println(String.format("%x %X %o %b %c %5s|%-5s|%05d", 255, 255, 8, true, 'c', "ab", "cd", 42));
        System.out.println(String.format("%,d %,.2f %+d %% %10.3f|%-8.1f|", 1234567, 9876.543, 5, 3.14159, 2.25));
        System.out.println(String.format("%08.2f %S", 3.14159, "up"));
        System.out.printf(Locale.ENGLISH, "%s %s%n", List.of(1, 2), Optional.of("x"));
        System.out.println(String.format("%2$s %1$s", "a", "b"));
        Object o = args.length == 0 ? "text" : 5;
        System.out.println(o instanceof String s && s.length() == 4 ? "str" : "other");
        String t = "a b  c";
        System.out.println(String.join("-", t.split(" ")) + " " + String.join("-", t.split("\\s+")));
        System.out.println(Objects.hash(1, 2, 3) + " " + "abc".hashCode() + " " + List.of(1, 2).hashCode());
    }
}
