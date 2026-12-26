import java.util.HashMap;
import java.util.Map;

/** Keeps one value for each name; what is put twice has to be the same object. */
public class OnePerKind {
    static class Printer {
        final String name;

        Printer(String name) {
            this.name = name;
        }
    }

    static class Reader {
        int lines = 4;
    }

    private final Map<String, Object> all = new HashMap<>();

    boolean put(String key, Printer value) {
        Object old = all.put(key, value);
        return old == null || old == value;
    }

    boolean put(String key, Reader value) {
        Object old = all.put(key, value);
        return old == null || old == value;
    }

    void name(String key, String value) {
        all.put(key, value);
    }

    void count(String key, int value) {
        all.put(key, value);
    }

    int sum() {
        int sum = 0;
        for (Object one : all.values()) {
            if (one instanceof Integer n) {
                sum += n;
            } else if (one instanceof Reader r) {
                sum += r.lines;
            } else if (one instanceof Printer p) {
                sum += p.name.length();
            } else {
                sum += 100;
            }
        }
        return sum;
    }

    public static void main(String[] args) {
        OnePerKind it = new OnePerKind();
        Printer first = new Printer("first");
        Printer second = new Printer("second");
        Reader reader = new Reader();
        System.out.println(it.put("out", first) + " " + it.put("out", first) + " " + it.put("out", second));
        System.out.println(it.put("in", reader) + " " + it.put("in", reader) + " " + it.put("in", new Reader()));
        it.name("out", "none");
        System.out.println(it.put("out", first));
        it.count("in", 3);
        System.out.println(it.put("in", reader) + " " + it.sum());
        it.count("size", 30);
        reader.lines++;
        System.out.println(it.sum());
    }
}
