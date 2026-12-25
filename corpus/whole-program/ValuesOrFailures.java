import java.util.*;

/** Values that can be missing, tested once and then used, or a failure. */
public class ValuesOrFailures {
    static int phase(Map<String, String> fields, Map<String, Integer> phases) {
        String value = fields.get("phase");
        if (value == null || value.isEmpty() || value.startsWith("x") && value.length() > 3) {
            return -1;
        }
        Integer phase = value.length() > 1 ? phases.get(value) : null;
        if (phase == null) {
            throw new IllegalArgumentException("no phase " + value);
        }
        return phase;
    }
    public static void main(String[] args) {
        Map<String, Integer> phases = new HashMap<>();
        phases.put("early", 1);
        phases.put("late", 2);
        for (String s : List.of("early", "late", "", "xyzw", "q")) {
            Map<String, String> f = new HashMap<>();
            f.put("phase", s);
            try {
                System.out.println(phase(f, phases));
            } catch (IllegalArgumentException e) {
                System.out.println(e.getMessage());
            }
        }
        System.out.println(phase(new HashMap<>(), phases));
    }
}
