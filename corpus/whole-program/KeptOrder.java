// Maps and sets that give their entries in the order in which their keys came: what changes a
// value keeps that order, and a key that was taken out comes back at the end.
import java.util.*;
import java.util.stream.*;

public class KeptOrder {
    record Order(String city, String item, int count) {}

    static Map<String, Integer> totals(List<Order> orders) {
        Map<String, Integer> totals = new LinkedHashMap<>();
        for (Order order : orders) {
            totals.merge(order.city(), order.count(), Integer::sum);
        }
        return totals;
    }

    static List<String> withoutRepeats(List<String> words) {
        return new ArrayList<>(new LinkedHashSet<>(words));
    }

    public static void main(String[] args) {
        List<Order> orders = List.of(
            new Order("Oslo", "lamp", 3), new Order("Bern", "desk", 1), new Order("Oslo", "desk", 2),
            new Order("Rome", "lamp", 7), new Order("Bern", "lamp", 4), new Order("Aden", "sofa", 1));
        Map<String, Integer> totals = totals(orders);
        System.out.println(totals);
        totals.remove("Bern");
        totals.put("Oslo", 50);
        totals.put("Bern", 9);
        totals.putIfAbsent("Rome", 100);
        totals.computeIfPresent("Rome", (city, count) -> count + 1);
        totals.compute("Kiel", (city, count) -> count == null ? 1 : count + 1);
        for (Map.Entry<String, Integer> entry : totals.entrySet()) {
            System.out.println(entry.getKey() + ": " + entry.getValue());
            entry.setValue(entry.getValue() * 2);
        }
        totals.values().removeIf(count -> count > 20);
        System.out.println(totals.keySet() + " " + totals.values() + " " + totals.containsKey("Oslo"));

        Map<String, List<String>> cities = new LinkedHashMap<>();
        for (Order order : orders) {
            cities.computeIfAbsent(order.item(), item -> new ArrayList<>()).add(order.city());
        }
        cities.forEach((item, names) -> System.out.println(item + " " + String.join("/", names)));

        Map<String, List<Integer>> counts = orders.stream().collect(Collectors.groupingBy(
            Order::city, LinkedHashMap::new, Collectors.mapping(Order::count, Collectors.toList())));
        System.out.println(counts);

        Set<Integer> seen = new LinkedHashSet<>();
        for (int n = 7; !seen.contains(n); n = n * n % 40) {
            seen.add(n);
        }
        System.out.println(seen + " " + seen.size());
        seen.remove(9);
        seen.add(9);
        System.out.println(seen.iterator().next() + " " + seen);
        System.out.println(withoutRepeats(List.of("to", "be", "or", "not", "to", "be")));
        System.out.println(totals.equals(Map.of("Bern", 18, "Rome", 16, "Aden", 2, "Kiel", 2)));
        Set<Integer> sorted = new TreeSet<>(seen);
        System.out.println(sorted.equals(seen) + " " + sorted);
    }
}
