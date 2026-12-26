import java.util.ArrayList;
import java.util.Arrays;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.TreeMap;
import java.util.TreeSet;

// Containers that an anonymous subclass fills where they are made: in a static field, in a field, as a
// local, as what a method gives and as an argument.
public class FilledInBraces {
    private static final Map<Character, Integer> VALUES = new HashMap<>() {
        private static final long serialVersionUID = 1L;
        {
            put('I', 1);
            put('V', 5);
            put('X', 10);
        }
    };

    private final List<String> words = new ArrayList<String>() {{
        add("one");
        add("two");
    }};

    static int value(String roman) {
        int sum = 0;
        for (int i = 0; i < roman.length(); i++) {
            int here = VALUES.get(roman.charAt(i));
            int next = i + 1 < roman.length() ? VALUES.get(roman.charAt(i + 1)) : 0;
            sum += here < next ? -here : here;
        }
        return sum;
    }

    static TreeMap<String, Integer> sizes(String[] all) {
        return new TreeMap<>() {{
            for (String one : all) {
                put(one, one.length());
            }
            remove("");
        }};
    }

    static int count(List<Integer> all) {
        return all.size() + all.get(0);
    }

    String joined(String last) {
        List<String> all = new ArrayList<>(words) {{
            add(last);
            String first = get(0);
            add(first + size());
        }};
        return String.join(" ", all);
    }

    public static void main(String[] args) {
        System.out.println(value("XIV") + " " + value("IX") + " " + value("VIII"));
        System.out.println(sizes(new String[] {"pear", "", "fig"}));
        System.out.println(new FilledInBraces().joined("three"));
        System.out.println(count(new ArrayList<Integer>() {{
            add(7);
            addAll(Arrays.asList(1, 2));
        }}));
        System.out.println(new TreeSet<Integer>() {{
            add(3);
            add(1);
        }});
    }
}
