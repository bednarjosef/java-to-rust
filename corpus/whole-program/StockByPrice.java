import java.util.ArrayList;
import java.util.Collections;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.stream.Collectors;

/** Items that have an order of their own and are found by name, while others change them. */
public class StockByPrice {
    static class Item implements Comparable<Item> {
        private final String name;
        private final int price;
        private int count;

        Item(String name, int price, int count) {
            this.name = name;
            this.price = price;
            this.count = count;
        }

        void take(int n) {
            if (n > count) {
                throw new IllegalStateException("only " + count + " of " + name);
            }
            count -= n;
        }

        int worth() {
            return price * count;
        }

        @Override
        public int compareTo(Item other) {
            return Integer.compare(price, other.price);
        }

        @Override
        public String toString() {
            return name + " x" + count;
        }
    }

    static class Stock {
        private final Map<String, Item> byName = new HashMap<>();
        private final List<Item> items = new ArrayList<>();

        Item add(String name, int price, int count) {
            Item item = new Item(name, price, count);
            items.add(item);
            byName.put(name, item);
            return item;
        }

        List<Item> cheapest(int n) {
            List<Item> sorted = new ArrayList<>(items);
            Collections.sort(sorted);
            return sorted.subList(0, Math.min(n, sorted.size()));
        }

        List<String> names() {
            return items.stream().sorted(Collections.reverseOrder()).map(i -> i.name).collect(Collectors.toList());
        }

        void take(String name, int n) {
            Item item = byName.get(name);
            if (item == null) {
                throw new IllegalArgumentException("no " + name);
            }
            item.take(n);
        }

        int worth() {
            int sum = 0;
            for (Item item : items) {
                sum += item.worth();
            }
            return sum;
        }
    }

    public static void main(String[] args) {
        Stock stock = new Stock();
        Item lamp = stock.add("lamp", 40, 3);
        stock.add("chair", 25, 10);
        stock.add("table", 120, 1);
        stock.add("cup", 4, 60);
        System.out.println(stock.names() + " worth " + stock.worth());
        System.out.println(stock.cheapest(2));
        String[] wanted = {"lamp", "table", "sofa", "table"};
        for (String name : wanted) {
            try {
                stock.take(name, 1);
                System.out.println("took a " + name);
            } catch (IllegalStateException | IllegalArgumentException e) {
                System.out.println(e.getMessage());
            }
        }
        lamp.take(2);
        System.out.println(stock.cheapest(9) + " worth " + stock.worth());
        System.out.println(lamp.compareTo(stock.cheapest(1).get(0)) > 0 ? "lamps cost more" : "lamps are cheap");
    }
}
