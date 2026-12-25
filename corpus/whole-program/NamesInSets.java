import java.util.*;
import java.util.function.*;

/** Texts looked up in sets of constants. */
public class NamesInSets {
    private static final Set<String> SHARED = Set.of("Name", "Rarity", "Speed", "Flags", "Effect", "Range", "Tags", "Kind", "Side");
    record Row(Map<String, Object> fields, List<String> flags) {
        boolean sets(String column) { return fields.get(column) != null; }
    }
    static void check(Row row, Set<String> read) {
        for (String column : row.fields().keySet()) {
            if (SHARED.contains(column) && !Set.of("Flags", "Effect", "Range", "Tags", "Kind", "Side", "Name").contains(column) && !read.contains(column) && row.sets(column)) {
                System.out.println("unread " + column);
            }
        }
        for (String flag : row.flags()) {
            if (!Set.of("Reflected", "NoScaling").contains(flag)) System.out.println("flag " + flag);
        }
        if (!row.flags().stream().allMatch(it -> SHARED.contains(it) || Set.of("NoScaling").contains(it))) System.out.println("odd flags");
        List<String> all = new ArrayList<>(row.fields().keySet());
        all.addAll(row.flags());
        all.removeIf(it -> SHARED.contains(it));
        Collections.sort(all);
        System.out.println(all);
    }
    static int number(String text, IntFunction<String> name) {
        int kinds = 0;
        for (int i = 0; i < 3; i++) if (SHARED.contains(name.apply(i))) kinds++;
        return kinds + text.length();
    }
    public static void main(String[] args) {
        Map<String, Object> fields = new TreeMap<>();
        StringBuilder sb = new StringBuilder();
        for (String s : "Name=a Speed=3 Rarity= Extra=x".split(" ")) {
            String[] parts = s.split("=");
            fields.put(parts[0], parts.length > 1 ? parts[1] : null);
            sb.append(parts[0].charAt(0));
        }
        Row row = new Row(fields, new ArrayList<>(List.of("No" + "Scaling", "Re" + sb)));
        check(row, Set.of("Name", sb.toString()));
        System.out.println(number(sb.toString(), i -> i == 1 ? "Na" + "me" : "x" + i));
    }
}
