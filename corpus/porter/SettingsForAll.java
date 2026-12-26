import java.util.*;

/** Settings of several shops; each service of a shop keeps those of its shop. */
public class SettingsForAll {
    static final class Settings {
        final String currency;
        final double taxRate;
        final Map<String, Integer> shipping = new HashMap<>();

        Settings(String currency, double taxRate) { this.currency = currency; this.taxRate = taxRate; }

        Settings ship(String country, int cost) { shipping.put(country, cost); return this; }
        int shippingTo(String country) { return shipping.getOrDefault(country, 25); }
    }

    static class Prices {
        private final Settings settings;
        private int asked;
        Prices(Settings settings) { this.settings = settings; }
        double gross(double net) { asked++; return net * (1 + settings.taxRate); }
        String shown(double amount) { return String.format("%.2f %s", amount, settings.currency); }
    }

    static class Shipping {
        private final Settings settings;
        private int parcels;
        Shipping(Settings settings) { this.settings = settings; }
        int cost(String country) { parcels++; return settings.shippingTo(country); }
    }

    static class Shop {
        private final String name;
        private final Settings settings;
        private final Prices prices;
        private final Shipping shipping;
        private double total;

        Shop(String name, Settings settings) {
            this.name = name;
            this.settings = settings;
            this.prices = new Prices(settings);
            this.shipping = new Shipping(settings);
        }

        void order(double net, String country) {
            total += prices.gross(net) + shipping.cost(country);
        }

        String report() {
            return name + ": " + prices.shown(total) + ", " + prices.asked + " prices, " + shipping.parcels + " parcels, tax " + settings.taxRate;
        }
    }

    public static void main(String[] args) {
        Settings home = new Settings("CZK", 0.21).ship("CZ", 5).ship("DE", 9);
        Settings abroad = new Settings("EUR", 0.19).ship("DE", 4);
        List<Shop> shops = new ArrayList<>();
        shops.add(new Shop("Praha", home));
        shops.add(new Shop("Brno", home));
        shops.add(new Shop("Berlin", abroad));
        for (int i = 0; i < 12; i++) shops.get(i % shops.size()).order(10 * i, i % 2 == 0 ? "CZ" : "DE");
        for (Shop shop : shops) System.out.println(shop.report());
    }
}
