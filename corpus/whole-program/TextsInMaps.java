import java.util.*;
public class TextsInMaps {
    enum Side { LEFT, RIGHT }
    static final Map<Side, StringBuilder> LETTERS = new EnumMap<>(Side.class);
    static void add(Side s, String t) {
        LETTERS.computeIfAbsent(s, k -> new StringBuilder()).append(t);
    }
    public static void main(String[] args) {
        add(Side.LEFT, "a"); add(Side.RIGHT, "b"); add(Side.LEFT, "c");
        Map<String, StringBuilder> m = new TreeMap<>();
        for (String s : "one two three four".split(" ")) {
            m.computeIfAbsent(s.substring(0, 1), k -> new StringBuilder()).append(s);
        }
        System.out.println(LETTERS + " " + m);
    }
}
