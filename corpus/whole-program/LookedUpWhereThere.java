import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import java.util.TreeMap;

/** Values that are looked up only where a test has found them, and what is there without them. */
public class LookedUpWhereThere {
    static final class Settings {
        final Map<String, String> all = new TreeMap<>();
        final Map<String, List<Integer>> rows = new TreeMap<>();

        String title() {
            return all.containsKey("Title") ? all.get("Title").trim() : "none";
        }

        Integer width() {
            return all.containsKey("Width") ? Integer.valueOf(all.get("Width").length() * 8) : null;
        }

        int sum(String row) {
            int sum = 0;
            if (rows.containsKey(row) && !rows.get(row).isEmpty()) {
                for (int n : rows.get(row)) {
                    sum += n;
                }
                sum += rows.get(row).size();
            }
            return sum;
        }

        String first(String row, boolean loud) {
            String found = rows.containsKey(row) ? "first " + rows.get(row).get(0) : null;
            String mark = loud ? "!" : null;
            if (found == null) {
                return mark == null ? "nothing" : "nothing" + mark;
            }
            return mark == null ? found : found + mark;
        }

        int longest(String row) {
            if (!rows.containsKey(row)) {
                return -1;
            }
            int most = 0;
            for (int n : rows.get(row)) {
                most = Math.max(most, n);
            }
            return most * 10 + rows.get(row).size();
        }

        boolean isLong(String row, boolean strict) {
            return !(!strict || longest(row) < 0) && rows.get(row).size() > 2;
        }
    }

    public static void main(String[] args) {
        Settings a = new Settings();
        a.all.put("Title", "  The first ");
        a.all.put("Width", "wide");
        a.rows.put("odd", new ArrayList<>(List.of(1, 3, 5)));
        a.rows.put("even", new ArrayList<>(List.of(2, 4)));
        Settings b = new Settings();
        b.rows.put("odd", new ArrayList<>());
        for (Settings s : List.of(a, b)) {
            Integer width = s.width();
            System.out.println(s.title() + " " + (width == null ? "-" : "" + (width + 1)) + " " + s.sum("odd") + " "
                    + s.sum("even") + " " + s.sum("other"));
        }
        System.out.println(a.first("odd", true) + " " + a.first("other", true) + " " + b.first("even", false) + " "
                + a.first("even", false));
        System.out.println(a.longest("odd") + " " + a.longest("other") + " " + b.longest("odd"));
        System.out.println(a.isLong("odd", true) + " " + a.isLong("even", true) + " " + b.isLong("none", true) + " "
                + a.isLong("odd", false));
        if (!b.all.containsKey("Title")) {
            System.out.println("no title");
        }
    }
}
