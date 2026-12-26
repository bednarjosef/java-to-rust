import java.util.*;

/** What may stand in an address as it is, and what is written as a number. */
public class Allowed {
    /** For others, who may change it. */
    static final BitSet COPY;
    private static final BitSet PLAIN = new BitSet(128);
    private static final Map<Character, String> NAMES = new HashMap<>();
    static final int COUNT;

    static {
        for (int i = 'a'; i <= 'z'; i++) PLAIN.set(i);
        for (int i = '0'; i <= '9'; i++) PLAIN.set(i);
        PLAIN.set('-');
        PLAIN.set('.');
        COPY = (BitSet) PLAIN.clone();
    }

    static {
        NAMES.put('&', "and");
        NAMES.put('%', "percent");
        COUNT = NAMES.size();
    }

    static String written(String s) {
        StringBuilder out = new StringBuilder();
        for (char c : s.toCharArray()) {
            if (PLAIN.get(c)) {
                out.append(c);
            } else if (NAMES.containsKey(c)) {
                out.append('(').append(NAMES.get(c)).append(')');
            } else {
                out.append('%').append(Integer.toHexString(c));
            }
        }
        return out.toString();
    }

    public static void main(String[] args) {
        System.out.println(written("a-b & c.9 50%"));
        System.out.println(COUNT + " " + PLAIN.cardinality());
    }
}
