import java.util.*;

public class SmallWords {
    static final class Refused extends Exception { Refused(String m) { super(m); } }
    static boolean near(int dx, int dy, int range) {
        return Integer.compareUnsigned(dx * dx + dy * dy, range * range) <= 0;
    }
    static boolean far(int d, int limit) { return Integer.compareUnsigned(d, limit) > 0 || Integer.compareUnsigned(d, 7) == 0; }
    static void check(String name, List<String> known) throws Refused {
        if (!known.contains(name)) { throw new Refused(name + " is not known"); }
    }
    static void checkAll(String first, String second, List<String> known) throws Refused {
        check(first, known);
        check(second, known);
    }
    static void checkEach(Map<String, String> names, List<String> known) throws Refused {
        for (String name : names.keySet()) { say(names.get(name), known.size()); check(name, known); }
        check("a", known);
    }
    static void say(String name, int n) throws Refused {
        if (n > 5) { throw new Refused("too many for " + name); }
        System.out.println("(" + name + ")");
    }
    public static void main(String[] args) {
        System.out.println(near(3, 4, 5) + " " + near(60000, 4, 5) + " " + far(-1, 9) + " " + far(7, 9));
        Map<String, String> names = new TreeMap<>();
        names.put("a", null); names.put("b", "bee");
        for (List<String> known : List.of(List.of("a", "b"), List.of("a"), List.of("a", "b", "c", "d", "e", "f"))) {
            try { checkAll("a", "b", known); checkEach(names, known); System.out.println("fine"); }
            catch (Refused e) { System.out.println(e.getMessage()); }
        }
    }
}
