import java.util.*;

/** Lists of texts that become arrays and lists of anything. */
public class WidenedOnTheWay {
    static String fill(String pattern, Object... args) {
        StringBuilder out = new StringBuilder();
        int next = 0;
        for (char c : pattern.toCharArray()) {
            if (c == '%') out.append(show(args[next++]));
            else out.append(c);
        }
        return out.toString();
    }

    static String show(Object value) {
        if (value instanceof Integer n) return "#" + n;
        if (value instanceof String s) return "'" + s + "'";
        return String.valueOf(value);
    }

    static List<String> shown(int... numbers) {
        List<String> all = new ArrayList<>();
        for (int n : numbers) all.add(n + "!");
        return all;
    }

    public static void main(String[] args) {
        List<String> names = shown(1, 2);
        System.out.println(fill("% and %", names.toArray()));
        System.out.println(fill("%, %", 3, "four"));
        List<Object> all = new ArrayList<>(names);
        all.add(7);
        all.addAll(List.of("x", "y"));
        all.add(2.5);
        System.out.println(all.size() + " " + all);
        for (Object one : all) System.out.print(show(one) + " ");
        System.out.println();
        Object[] few = shown(8).toArray();
        System.out.println(few.length + " " + few[0]);
        names.add("later");
        System.out.println(names + " " + all.contains("later"));
    }
}
