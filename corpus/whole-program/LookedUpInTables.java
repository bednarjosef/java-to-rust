import java.util.*;

/** LookedUpInTables that never change: what is only looked up in them is known when the program is compiled. */
public class LookedUpInTables {
    enum Metal { IRON, COPPER, GOLD, LEAD }

    static class Codes {
        static final String FIRST = "10.1";
        static final String SECOND = "10.2";
        static final int BLOCKED = 16;
        static final int CELL = 500;
    }

    static final Set<String> VERSIONS = Set.of(Codes.FIRST, Codes.SECOND);
    static final Set<String> WORDS = Set.of(
        "all", "any", "are", "as", "be", "but", "by", "for", "from", "has", "have", "he", "in", "is", "it",
        "its", "not", "of", "on", "or", "she", "that", "the", "they", "this", "to", "was", "were", "with");
    static final Set<String> SHOWN = Set.of("Color", "Sound", "Icon");
    static final Set<String> UNREAD = Set.of("Notes");
    static final Set<String> PENDING = Set.of();
    static final Map<String, Integer> SIZES = Map.of("small", 1, "middle", 5, "large", 9);
    static final Map<String, Integer> LEVELS = Map.of("low", 10, "high", 90);
    static final Map<Metal, Double> WEIGHTS = new EnumMap<>(Metal.class);
    static final Map<Character, String> MORSE = new HashMap<>();
    static final Map<Integer, String> NUMERALS = Map.ofEntries(Map.entry(1, "I"), Map.entry(5, "V"), Map.entry(10, "X"));
    static final int REJECTED = Codes.BLOCKED | 1 << 3;
    static final int HALF = Codes.CELL / 2;
    static final String[] NAMES = {Codes.FIRST, Codes.SECOND, "11.0"};

    static {
        WEIGHTS.put(Metal.IRON, 7.87);
        WEIGHTS.put(Metal.COPPER, 8.96);
        WEIGHTS.put(Metal.GOLD, 19.3);
        WEIGHTS.put(Metal.LEAD, 11.34);
        MORSE.put('a', ".-");
        MORSE.put('b', "-...");
        MORSE.put('s', "...");
        MORSE.put('o', "---");
    }

    static String unknown(List<String> columns, Set<String> shown, Set<String> unread, Set<String> pending) {
        StringBuilder out = new StringBuilder();
        for (String column : columns) {
            if (pending.contains(column)) {
                out.append('?');
            }
            if (!shown.contains(column) && !unread.contains(column)) {
                out.append(column).append(' ');
            }
        }
        return out.toString().trim();
    }

    static double weight(Metal metal, double volume) {
        return WEIGHTS.get(metal) * volume;
    }

    static String signal(String text) {
        StringBuilder out = new StringBuilder();
        for (char c : text.toCharArray()) {
            out.append(MORSE.getOrDefault(c, "?")).append(' ');
        }
        return out.toString().trim();
    }

    static int size(String name) {
        Integer size = SIZES.get(name);
        if (size == null) {
            throw new IllegalArgumentException("no size " + name);
        }
        return size;
    }

    static String numeral(int n) {
        return NUMERALS.containsKey(n) ? NUMERALS.get(n) : "none for " + n;
    }

    public static void main(String[] args) {
        String text = args.length > 0 ? args[0] : "the parts of the engine that are not in it";
        int small = 0;
        for (String word : text.split(" ")) {
            if (WORDS.contains(word)) {
                small++;
            }
        }
        System.out.println(small + " small words");
        System.out.println(VERSIONS.contains("10.2") + " " + VERSIONS.contains(text) + " " + PENDING.contains(text));
        System.out.println(unknown(List.of("Color", "Speed", "Notes", "Range"), SHOWN, UNREAD, PENDING));
        System.out.println(size("small") + size("large"));
        try {
            size(text);
        } catch (IllegalArgumentException e) {
            System.out.println(e.getMessage());
        }
        System.out.println(LEVELS.getOrDefault("low", 50) + " " + LEVELS.getOrDefault("other", 50));
        for (Metal metal : Metal.values()) {
            System.out.printf("%s %.2f%n", metal, weight(metal, 2));
        }
        System.out.println(signal("sos b"));
        System.out.println(numeral(5) + ", " + numeral(6));
        for (int x = 14; x < 18; x++) {
            System.out.println(x + ((x & REJECTED) != 0 ? " rejected" : " kept, " + (x + HALF)));
        }
        System.out.println(NAMES[text.length() % 3]);
    }
}
