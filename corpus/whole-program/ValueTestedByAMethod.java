import java.util.*;

/** A value that a method tests, and that is used afterwards. */
public class ValueTestedByAMethod {
    record Node(String text, int number, boolean isText) {}
    static boolean unset(Node n) { return n == null || n.isText() && n.text().isEmpty(); }
    static int phase(Map<String, Node> fields, Map<String, Integer> phases) {
        Node value = fields.get("phase");
        if (unset(value)) {
            return -1;
        }
        Integer phase = value.isText() ? phases.get(value.text()) : null;
        if (phase == null) {
            throw new IllegalArgumentException("no phase " + value.text());
        }
        return phase;
    }
    static double number(Map<String, Node> fields, String name, double fallback) {
        Node value = fields.get(name);
        if (unset(value)) return fallback;
        if (value.isText()) throw new IllegalStateException(name + " is " + value.text());
        return value.number() / 2.0;
    }
    public static void main(String[] args) {
        Map<String, Integer> phases = new HashMap<>();
        phases.put("early", 1);
        phases.put("late", 2);
        for (Node s : List.of(new Node("early", 0, true), new Node("late", 0, true), new Node("", 0, true), new Node("", 7, false), new Node("q", 0, true))) {
            Map<String, Node> f = new HashMap<>();
            f.put("phase", s);
            try { System.out.println(phase(f, phases)); } catch (IllegalArgumentException e) { System.out.println(e.getMessage()); }
            try { System.out.println(number(f, "phase", 0.5)); } catch (IllegalStateException e) { System.out.println(e.getMessage()); }
        }
        System.out.println(phase(new HashMap<>(), phases) + " " + number(new HashMap<>(), "x", 2.5));
    }
}
