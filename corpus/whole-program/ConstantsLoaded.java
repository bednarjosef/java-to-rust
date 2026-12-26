import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;

/** An enum whose constants are filled by a function of the class around it, from a text. */
public class ConstantsLoaded {
    private static final int none = -1;

    enum Table {
        small("lt=60;gt=62;", 2),
        large("amp=38;copy=169;gt=62;lt=60;ne=8800,824;", 5);

        private static final List<String> longestFirst = new ArrayList<>(8);

        static {
            longestFirst.addAll(Arrays.asList(large.names));
            longestFirst.sort((a, b) -> b.length() != a.length() ? b.length() - a.length() : a.compareTo(b));
        }

        private String[] names;
        private int[] values;

        Table(String text, int size) {
            load(this, text, size);
        }

        int valueOf(String name, int missing) {
            for (int i = 0; i < names.length; i++) {
                if (names[i].equals(name)) {
                    return values[i];
                }
            }
            return missing;
        }
    }

    private static void load(Table table, String text, int size) {
        table.names = new String[size];
        table.values = new int[size];
        int i = 0;
        for (String entry : text.split(";")) {
            int is = entry.indexOf('=');
            String name = entry.substring(0, is);
            String[] codes = entry.substring(is + 1).split(",");
            table.names[i] = name;
            table.values[i] = Integer.parseInt(codes[0]);
            if (codes.length > 1) {
                table.values[i] += Integer.parseInt(codes[1]);
            }
            i++;
        }
        if (i != size) {
            throw new IllegalArgumentException("Unexpected count of names: " + i);
        }
    }

    static String find(String name) {
        int value = Table.large.valueOf(name, none);
        return value == none ? "nothing" : "&#" + value;
    }

    public static void main(String[] args) {
        for (Table table : Table.values()) {
            System.out.println(table + " " + table.names.length + " " + table.valueOf("lt", 0) + " " + table.valueOf("amp", 0));
        }
        System.out.println(Table.longestFirst);
        for (String name : List.of("amp", "ne", "gt", "yen")) {
            System.out.println(name + " " + find(name));
        }
    }
}
