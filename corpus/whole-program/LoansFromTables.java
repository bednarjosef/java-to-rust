import java.util.*;
import java.util.function.*;

/** Rows of a table behind methods that fail, loops in steps, and tests on what may be missing. */
public class LoansFromTables {
    record Request(int priority, String name) {}
    static class Table {
        final Map<String, List<Integer>> rows = new HashMap<>();
        final String version;
        Table(String version) { this.version = version; }
        List<Integer> row(String name) {
            List<Integer> row = rows.get(name);
            if (row == null) throw new IllegalStateException("table " + version + " has no " + name);
            return row;
        }
        boolean has(String table, String key) { return row(table).size() > key.length(); }
    }
    static class Channel {
        final List<Request> requests = new ArrayList<>();
        final Set<String> flags = new HashSet<>();
    }
    static int[] lengths(int n) { int[] a = new int[n]; for (int i = 0; i < n; i++) a[i] = i * i % 7; return a; }
    static int stepped(int[] roads) {
        int sum = 0;
        for (int i = 0; i < roads.length; i += 3) sum += roads[i] * i;
        return sum;
    }
    static long mask(int low, int high) { return -1L >>> 63 - (high - low) << low; }
    static int delay(int[] delays, int hops) { return delays[Math.min(hops, delays.length) - 1]; }
    static List<Integer> read(Map<Integer, List<Integer>> a, Map<Integer, List<Integer>> b, boolean first, int key) {
        return (first ? a : b).get(key);
    }
    static String best(Channel c, int tick) {
        Map<String, Request> best = new TreeMap<>();
        for (Request r : c.requests) {
            Request current = best.get(r.name());
            int p = current != null ? current.priority() : -1;
            if (p >= r.priority() + tick) continue;
            best.put(r.name(), r);
        }
        StringBuilder out = new StringBuilder();
        for (Map.Entry<String, Request> e : best.entrySet()) out.append(e.getKey()).append(e.getValue().priority()).append(' ');
        return out.toString();
    }
    static boolean known(Table t, Channel c, String name) {
        return name != null && t.has("rows", name) && !c.flags.stream().allMatch(f -> Set.of("Hidden").contains(f));
    }
    public static void main(String[] args) {
        Table t = new Table("v1");
        t.rows.put("rows", new ArrayList<>(List.of(1, 2, 3, 4)));
        Channel c = new Channel();
        c.requests.add(new Request(3, "a"));
        c.requests.add(new Request(1, "a"));
        c.requests.add(new Request(2, "b"));
        c.requests.add(new Request(9, "b"));
        c.flags.add("Hidden");
        System.out.println(best(c, 0) + best(c, 2));
        System.out.println(known(t, c, "abc") + " " + known(t, c, null));
        c.flags.add("Shown");
        System.out.println(known(t, c, "abc") + " " + known(t, c, "abcdef"));
        System.out.println(stepped(lengths(12)) + " " + mask(3, 9) + " " + delay(lengths(5), 3) + " " + delay(lengths(5), 30));
        Map<Integer, List<Integer>> a = new HashMap<>(), b = new HashMap<>();
        a.put(1, List.of(5, 6));
        b.put(1, List.of(7));
        System.out.println(read(a, b, true, 1) + " " + read(a, b, false, 1) + " " + read(a, b, true, 2));
        try { t.row("cells"); } catch (IllegalStateException e) { System.out.println(e.getMessage()); }
        Map<String, Integer> made = new HashMap<>();
        for (String s : List.of("x", "yy", "x")) {
            made.computeIfAbsent(s, k -> t.row("rows").get(k.length()));
        }
        System.out.println(made.get("x") + made.get("yy"));
        String text = "a,b,,c";
        String[] tokens = text.split(",");
        int n = 0;
        for (int i = 0; i < tokens.length; i++) { if (tokens[i].isEmpty()) continue; n = n * 10 + i; }
        System.out.println(n);
    }
}
