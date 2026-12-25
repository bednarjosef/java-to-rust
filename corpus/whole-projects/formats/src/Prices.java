import java.util.List;
import java.util.Locale;
import java.util.Optional;

/** Formats that name the locale that they are for, and one of an object that its own arguments change. */
public class Prices {
    record Price(String name, double amount, int count) {
        String line() {
            return String.format(Locale.US, "%-6s %8.2f x%d", name, amount, count);
        }
    }

    static class Till {
        int sales;

        int sell() {
            sales++;
            return sales;
        }

        @Override
        public String toString() {
            return "till " + sales;
        }
    }

    public static void main(String[] args) {
        List<Price> prices = List.of(new Price("bread", 3.5, 2), new Price("salt", 0.754, 10), new Price("oven", 1299, 1));
        double total = 0;
        for (Price price : prices) {
            System.out.println(price.line());
            total += price.amount() * price.count();
        }
        System.out.printf(Locale.ENGLISH, "%.2f %s%n", total, Optional.of("x"));
        System.out.println("Mixed".toUpperCase(Locale.ROOT) + String.format(Locale.ROOT, " %d", prices.size()));
        Till till = new Till();
        System.out.println(String.format("%s|%d|%s", till, till.sell(), till));
    }
}
