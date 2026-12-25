import java.util.*;
import java.util.stream.*;

/** Rows as maps, whose values can be missing: grouped, sorted, summed, and the last one of each key. */
public class RowsOfMaps {
    record Sale(String region, String product, int units, double price) {
        double total() { return units * price; }
    }

    static List<Sale> parse(String text) {
        List<Sale> sales = new ArrayList<>();
        String[] lines = text.split("\n"), head = lines[0].split(",");
        for (int i = 1; i < lines.length; i++) {
            String[] fields = lines[i].split(",");
            Map<String, String> row = new HashMap<>();
            for (int j = 0; j < head.length && j < fields.length; j++) row.put(head[j].trim(), fields[j].trim());
            sales.add(new Sale(row.get("region"), row.get("product"), Integer.parseInt(row.getOrDefault("units", "0")),
                    Double.parseDouble(row.getOrDefault("price", "0"))));
        }
        return sales;
    }

    public static void main(String[] args) {
        List<Sale> sales = parse("region,product,units,price\nnorth,widget,10,2.5\nsouth,gadget,4,10\nnorth,gizmo,1,99.5\nsouth,widget,2,2.5\n");
        Map<String, Double> totals = sales.stream()
                .collect(Collectors.groupingBy(Sale::region, TreeMap::new, Collectors.summingDouble(Sale::total)));
        totals.forEach((region, total) -> System.out.printf("%-6s %8.2f%n", region, total));
        Map<String, Integer> units = sales.stream()
                .collect(Collectors.groupingBy(Sale::product, TreeMap::new, Collectors.summingInt(Sale::units)));
        System.out.println(units);
        System.out.println(sales.stream().map(Sale::product).distinct().sorted().toList());
        Map<String, Sale> last = sales.stream()
                .collect(Collectors.toMap(Sale::region, s -> s, (a, b) -> b, LinkedHashMap::new));
        for (Sale s : last.values()) System.out.println(s.region() + " " + s.units());
        Map<String, Integer> first = sales.stream()
                .collect(Collectors.toMap(Sale::region, Sale::units, (a, b) -> a, TreeMap::new));
        System.out.println(first);
        System.out.println(sales.stream().max(Comparator.comparing(Sale::product)).get().units());
    }
}
