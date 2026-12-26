import java.util.ArrayList;
import java.util.Collections;
import java.util.List;
import java.util.Map;
import java.util.TreeMap;

/** A constructor that takes the builder, and a method that gets a builder to go on with. */
public class OrdersFromBuilders {
    static final class Order {
        private final String customer;
        private final List<String> lines;
        private final Map<String, Integer> totals;
        private final String note;
        private final int discount;

        private Order(Builder builder) {
            this.customer = builder.customer;
            this.lines = Collections.unmodifiableList(builder.lines);
            this.totals = builder.totals;
            this.note = builder.note;
            this.discount = builder.discount;
        }

        int total() {
            int sum = 0;
            for (int price : totals.values()) {
                sum += price;
            }
            return sum - sum * discount / 100;
        }

        void pay(String line) {
            Integer price = totals.remove(line);
            System.out.println(customer + " pays " + price + " for " + line + ", " + total() + " to go");
        }

        @Override
        public String toString() {
            return customer + ": " + lines + " " + totals + (note == null ? "" : " (" + note + ")");
        }

        static Builder builder(String customer) {
            return new Builder(customer);
        }

        static final class Builder {
            private final String customer;
            private final List<String> lines = new ArrayList<>();
            private final Map<String, Integer> totals = new TreeMap<>();
            private String note;
            private int discount;

            Builder(String customer) {
                this.customer = customer;
            }

            Builder line(String name, int price) {
                lines.add(name);
                totals.merge(name, price, Integer::sum);
                return this;
            }

            Builder note(String note) {
                this.note = note;
                return this;
            }

            Builder discount(int percent) {
                if (percent < 0 || percent > 100) {
                    throw new IllegalArgumentException("discount: " + percent);
                }
                this.discount = percent;
                return this;
            }

            Order build() {
                if (lines.isEmpty()) {
                    throw new IllegalStateException(customer + " orders nothing");
                }
                return new Order(this);
            }
        }
    }

    static void fill(Order.Builder builder, int n) {
        for (int i = 0; i < n; i++) {
            builder.line("part " + i % 3, 10 + i);
        }
        if (n > 3) {
            builder.note("many parts").discount(n);
        }
    }

    public static void main(String[] args) {
        Order first = Order.builder("Ann").line("tea", 4).line("cup", 11).line("tea", 5).note("a gift").build();
        System.out.println(first + " " + first.total());
        first.pay("cup");
        System.out.println(first);

        List<Order> orders = new ArrayList<>();
        for (int n = 2; n < 6; n++) {
            Order.Builder builder = Order.builder("Customer " + n);
            fill(builder, n);
            orders.add(builder.build());
        }
        for (Order order : orders) {
            System.out.println(order + " " + order.total());
        }
        orders.get(1).pay("part 0");

        try {
            System.out.println(Order.builder("Bob").build());
        } catch (IllegalStateException e) {
            System.out.println(e.getMessage());
        }
        try {
            Order.builder("Eve").line("hat", 20).discount(101);
        } catch (IllegalArgumentException e) {
            System.out.println(e.getMessage());
        }
    }
}
