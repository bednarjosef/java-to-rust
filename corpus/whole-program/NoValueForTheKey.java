import java.util.HashMap;
import java.util.Map;
import java.util.function.IntSupplier;

/** Maps that ask a function for a value, where the function says that there is none. */
public class NoValueForTheKey {
    private static final Map<Character, Integer> VALUES = new HashMap<>(Map.of('I', 1, 'V', 5, 'X', 10));
    private static final Map<String, Integer> SIZES = new HashMap<>();

    private static int valueOf(char symbol) {
        return VALUES.computeIfAbsent(symbol, c -> {
            throw new IllegalArgumentException("no symbol: " + c);
        });
    }

    private static int number(String text) {
        int sum = 0;
        int most = 0;
        for (int i = text.length() - 1; i >= 0; i--) {
            int value = valueOf(text.charAt(i));
            sum += value >= most ? value : -value;
            most = Math.max(most, value);
        }
        return sum;
    }

    private static int size(String name) {
        return SIZES.computeIfAbsent(name, n -> {
            if (n.length() > 3) {
                return n.length() * 2;
            }
            if (n.isEmpty()) {
                throw new IllegalStateException("no name");
            }
            return 1;
        });
    }

    private static int less(String name) {
        return SIZES.compute(name, (n, old) -> {
            if (old == null) {
                throw new IllegalStateException("never asked for " + n);
            }
            return old - 1;
        });
    }

    private static void show(String what, IntSupplier value) {
        try {
            System.out.println(what + " is " + value.getAsInt());
        } catch (IllegalArgumentException e) {
            System.out.println(what + ": " + e.getMessage());
        } catch (IllegalStateException e) {
            System.out.println(what + " fails: " + e.getMessage());
        }
    }

    public static void main(String[] args) {
        for (String text : new String[] {"XIV", "XIZ", "", "VIII"}) {
            show("'" + text + "'", () -> number(text));
        }
        for (String name : new String[] {"window", "", "me"}) {
            show("the size of '" + name + "'", () -> size(name));
            show("one less", () -> less(name));
        }
        System.out.println(VALUES.size() + " " + SIZES.size());
    }
}
