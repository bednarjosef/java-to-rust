import java.math.BigDecimal;
import java.math.RoundingMode;
import java.util.Arrays;
import java.util.LinkedHashMap;
import java.util.Map;
import java.util.TreeSet;

/** Methods that give their own object back, so that one call can follow another. */
public class CallsInARow {
    static class Order {
        private final Map<String, Integer> lines = new LinkedHashMap<>();
        private final Map<String, String> notes = new LinkedHashMap<>();
        private int fee;

        Order add(String name, int count) {
            lines.merge(name, count, Integer::sum);
            return this;
        }

        Order fee(int more) {
            fee += more;
            return this;
        }

        Order note(String name, String text) {
            if (notes.putIfAbsent(name, text) != null) {
                throw new IllegalStateException(name + " has a note: " + notes.get(name));
            }
            return this;
        }

        int count() {
            return lines.values().stream().mapToInt(Integer::intValue).sum();
        }

        @Override
        public String toString() {
            return lines + " " + notes + " +" + fee;
        }
    }

    static BigDecimal share(String of, int parts) {
        return new BigDecimal(of).divide(BigDecimal.valueOf(parts), 2, RoundingMode.HALF_UP);
    }

    static TreeSet<String> sorted(String... names) {
        return new TreeSet<>(Arrays.asList(names));
    }

    public static void main(String[] args) {
        Order order = new Order().add("tea", 2).add("cup", 1).add("tea", 3).fee(4);
        System.out.println(order + " " + order.count());
        order.fee(1).note("tea", "green").add("pot", 1);
        System.out.println(order + " " + order.count());
        System.out.println(new Order().add("jug", 7).count());
        try {
            order.note("cup", "blue").note("tea", "black");
        } catch (IllegalStateException e) {
            System.out.println(e.getMessage());
        }
        System.out.println(order);
        System.out.println(share("10.00", 3) + " " + share("-1", 8) + " " + share("0.125", 1));
        System.out.println(sorted("tea", "cup", "pot", "cup"));
    }
}
