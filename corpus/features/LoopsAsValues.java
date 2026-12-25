import java.util.*;

/** Loops that work out one value: sums, counts, tests, the first and the least of several. */
public class LoopsAsValues {
    static class Item {
        final String name;
        int price;
        final double weight;

        Item(String name, int price, double weight) {
            this.name = name;
            this.price = price;
            this.weight = weight;
        }
    }

    static class Shop {
        final List<Item> items = new ArrayList<>();
        final Map<String, Integer> stock = new TreeMap<>();

        int total() {
            int total = 0;
            for (Item item : items) {
                total += item.price * stock.getOrDefault(item.name, 1);
            }
            return total;
        }

        int cheap(int limit) {
            int count = 0;
            for (Item item : items) {
                if (item.price < limit) count++;
            }
            return count;
        }

        Item find(String name) {
            for (Item item : items) {
                if (item.name.equals(name)) return item;
            }
            return null;
        }

        Item cheapest() {
            Item best = null;
            for (Item item : items) {
                if (best == null || item.price < best.price) best = item;
            }
            return best;
        }

        Item dearest() {
            Item best = null;
            for (Item item : items) {
                if (item.price > 0 && (best == null || item.price > best.price)) best = item;
            }
            return best;
        }

        Item lastDearest() {
            Item best = null;
            for (Item item : items) {
                if (best == null || best.price <= item.price) best = item;
            }
            return best;
        }

        Item heaviest() {
            Item best = items.get(0);
            for (Item item : items) {
                if (item.weight > best.weight) best = item;
            }
            return best;
        }

        boolean sells(String name) {
            for (Item item : items) {
                if (item.name.equals(name) && item.price > 0) return true;
            }
            return false;
        }

        boolean allPriced() {
            for (Item item : items) {
                if (item.price <= 0) return false;
            }
            return true;
        }

        List<String> names(int limit) {
            List<String> out = new ArrayList<>();
            for (Item item : items) {
                if (item.price >= limit) out.add(item.name);
            }
            return out;
        }

        int inStock() {
            int sum = 0;
            for (Map.Entry<String, Integer> e : stock.entrySet()) {
                if (!e.getKey().startsWith("t")) sum += e.getValue();
            }
            return sum;
        }

        void discount(String name, int by) {
            Item item = find(name);
            if (item != null) item.price -= by;
        }
    }

    static int indexOf(int[] values, int wanted) {
        for (int i = 0; i < values.length; i++) {
            if (values[i] == wanted) return i;
        }
        return -1;
    }

    static int max(int[] values) {
        int best = values[0];
        for (int i = 1; i < values.length; i++) {
            if (values[i] > best) best = values[i];
        }
        return best;
    }

    static int least(int[] values) {
        int best = Integer.MAX_VALUE;
        for (int v : values) best = Math.min(best, v);
        return best;
    }

    static long squares(int n) {
        long sum = 0;
        for (int i = 1; i <= n; i++) {
            if (i % 3 == 0) continue;
            sum += (long) i * i;
        }
        return sum;
    }

    static int vowels(String text) {
        int count = 0;
        for (int i = 0; i < text.length(); i++) {
            char c = text.charAt(i);
            if (c == 'a' || c == 'e' || c == 'i' || c == 'o' || c == 'u') count++;
        }
        return count;
    }

    static boolean isPrime(int n) {
        if (n < 2) return false;
        for (int i = 2; i * i <= n; i++) {
            if (n % i == 0) return false;
        }
        return true;
    }

    static double mean(double[] values) {
        double sum = 0;
        for (double v : values) sum += v;
        return sum / values.length;
    }

    static int average(int[] values) {
        int sum = 0;
        for (int v : values) sum += v;
        return sum / values.length;
    }

    public static void main(String[] args) {
        Shop shop = new Shop();
        shop.items.add(new Item("tea", 5, 0.2));
        shop.items.add(new Item("rice", 3, 1.5));
        shop.items.add(new Item("oil", 9, 1.5));
        shop.items.add(new Item("jam", 9, 0.4));
        shop.items.add(new Item("salt", 3, 1.0));
        shop.stock.put("rice", 4);
        shop.stock.put("tea", 2);
        System.out.println(shop.total() + " " + shop.cheap(6) + " " + shop.cheap(1));
        System.out.println(shop.find("oil").price + " " + (shop.find("ham") == null));
        System.out.println(shop.cheapest().name + " " + shop.dearest().name + " " + shop.lastDearest().name
                + " " + shop.heaviest().name);
        System.out.println(shop.sells("jam") + " " + shop.sells("ham") + " " + shop.allPriced());
        shop.discount("jam", 9);
        System.out.println(shop.sells("jam") + " " + shop.allPriced() + " " + shop.names(4) + " " + shop.inStock());

        int[] values = {4, 8, 15, 16, 23, 42, 8};
        System.out.println(indexOf(values, 8) + " " + indexOf(values, 7) + " " + max(values) + " " + least(values)
                + " " + average(values));
        System.out.println(least(new int[0]) + " " + squares(10) + " " + vowels("a chain of steps") + " "
                + isPrime(97) + " " + isPrime(91));
        System.out.println(mean(new double[] {1.5, 2.5, 4}));

        boolean found = false;
        int steps = 0;
        for (int v : values) {
            steps++;
            if (v > 15) {
                found = true;
                break;
            }
        }
        System.out.println(found + " " + steps);
        int even = 0;
        for (int v : values) if (v % 2 == 0) even++;
        int most = 0;
        for (int v : values) most = Math.max(most, v % 10);
        List<Integer> odd = new ArrayList<>();
        for (int v : values) if (v % 2 != 0) odd.add(v * 2);
        System.out.println(even + " " + most + " " + odd);
        boolean sorted = true;
        for (int i = 1; i < values.length; i++) {
            if (values[i - 1] > values[i]) sorted = false;
        }
        System.out.println(sorted);
    }
}
