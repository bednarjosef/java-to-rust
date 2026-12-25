import java.util.*;
public class OddTexts {
    static final List<String> AMOUNTS = List.of("Base", "Tower", "Max");
    static final class Row {
        final String name; final Map<String, Object> cells = new LinkedHashMap<>(); final Set<String> read = new HashSet<>(); List<String> strategies = new ArrayList<>();
        Row(String name) { this.name = name; }
        boolean valid() {
            for (Map.Entry<String, Object> e : cells.entrySet()) {
                boolean ok = AMOUNTS.contains(e.getKey()) ? e.getValue() instanceof Integer : e.getKey().equals("Scaling");
                if (!ok) return false;
            }
            return true;
        }
        void check() {
            Set<String> inert = Set.of("Inert", "Odd");
            for (String column : cells.keySet()) {
                if (!read.contains(column) && !strategies.contains(column) && !inert.contains(column)) System.out.println(name + " does not read " + column);
            }
        }
        List<Integer> all(int n) { List<Integer> out = new ArrayList<>(); for (int i = 0; i < n; i++) out.add(i * cells.size()); return out; }
    }
    static boolean sure(Map<String, Object> cells) {
        for (Map.Entry<String, Object> e : cells.entrySet()) if (AMOUNTS.contains(e.getKey()) || KNOWN.contains(e.getKey())) return true;
        return false;
    }
    static final Set<String> KNOWN = Set.of("Base1", "Base2", "Max", "Min", "Mid", "Most", "Few", "Many", "None");
    public static void main(String[] args) {
        String end = args.length > 5 ? "x" : "";
        List<Row> rows = new ArrayList<>();
        for (String n : List.of("one", "two", "three")) { Row r = new Row(n); rows.add(r); }
        rows.get(0).cells.put("Base", 3); rows.get(0).cells.put("Scaling", true);
        rows.get(1).cells.put("Base", "x"); rows.get(1).cells.put("Inert", 1); rows.get(1).cells.put("Named" + end, 1);
        rows.get(1).strategies.add("Named" + end); rows.get(1).read.add("Base" + (args.length > 5 ? "x" : ""));
        rows.get(2).cells.put("Other", 1);
        for (Row r : rows) { System.out.println(r.name + " " + r.valid() + " " + sure(r.cells)); r.check(); }
        List<Integer> more = new ArrayList<>(rows.get(args.length).all(4)); more.add(9);
        System.out.println(more);
    }
}
