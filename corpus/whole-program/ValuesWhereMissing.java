import java.util.*;

/** What is there, or else something else, and texts that may be texts already. */
public class ValuesWhereMissing {
    enum Mode { ALL, SOME, NONE }
    private Mode mode;
    private List<String> names;
    private Map<String, Integer> counts;
    private String title;

    ValuesWhereMissing(Mode mode, String title) { this.mode = mode; this.title = title; }

    Mode mode() { return mode; }

    static String find(String key, Map<String, String> in) { return in.get(key); }

    String describe(String s, Map<String, String> in) {
        Mode m = mode();
        if (m == null) {
            m = Mode.SOME;
        }
        String found = find(s, in);
        if (found == null) {
            found = "nothing";
        }
        String t = title;
        if (t == null) {
            t = "untitled " + s;
        }
        switch (m) {
            case ALL: return "all " + found + t;
            case SOME: return "some " + found + t;
            default: return "none " + found + t;
        }
    }

    void add(String name) {
        if (names == null) {
            names = new ArrayList<>();
        }
        names.add(name);
        if (counts == null) {
            counts = new TreeMap<>();
        }
        counts.merge(name, 1, Integer::sum);
    }

    String text(Object value) {
        if (value instanceof String) {
            return (String) value;
        }
        return value.toString();
    }

    String shown(Object value) {
        String s;
        if (value instanceof String) {
            s = (String) value;
        } else {
            s = value.toString();
        }
        return s + "|" + (value instanceof String ? (String) value : value.toString());
    }

    List<String> names() {
        return names != null ? names : new ArrayList<>();
    }

    public static void main(String[] args) {
        Map<String, String> in = new HashMap<>();
        in.put("a", "b");
        for (ValuesWhereMissing u : new ValuesWhereMissing[] {new ValuesWhereMissing(null, "t"), new ValuesWhereMissing(Mode.ALL, null), new ValuesWhereMissing(Mode.NONE, "x")}) {
            System.out.println(u.describe("a", in) + " " + u.describe("b", in) + u.names());
            u.add("q");
            u.add("r");
            u.add("q");
            System.out.println(u.names + " " + u.counts + " " + u.text("s") + u.text(4) + u.shown(5) + u.shown(args.length > 0 ? "e" : 2.5) + u.text(args.length > 0 ? "e" : 2.5) + u.names());
        }
    }
}
