import java.util.*;
import java.util.stream.*;

/** Summaries of numbers: how many, their sum, the least and the greatest. */
public class Summaries {
    record Sale(String shop, int count, double price) {}

    public static void main(String[] args) {
        IntSummaryStatistics s = Stream.of("pear", "fig", "banana").mapToInt(String::length).summaryStatistics();
        System.out.println(s.getCount() + " " + s.getSum() + " " + s.getMin() + " " + s.getMax() + " " + s.getAverage());
        System.out.println(s);
        System.out.println(IntStream.range(0, 0).summaryStatistics());

        DoubleSummaryStatistics all = new DoubleSummaryStatistics();
        List<Sale> sales = List.of(new Sale("north", 3, 1.5), new Sale("south", 1, 20), new Sale("north", 2, 4.25));
        for (Sale one : sales) {
            all.accept(one.price());
        }
        System.out.printf("%.2f to %.2f, %.3f%n", all.getMin(), all.getMax(), all.getAverage());

        Map<String, IntSummaryStatistics> byShop =
                sales.stream().collect(Collectors.groupingBy(Sale::shop, TreeMap::new, Collectors.summarizingInt(Sale::count)));
        byShop.forEach((shop, of) -> System.out.println(shop + " " + of.getSum() + " " + of.getMax()));

        LongSummaryStatistics big = LongStream.of(1L << 40, 5, -3).summaryStatistics();
        LongSummaryStatistics more = new LongSummaryStatistics();
        more.accept(1L << 41);
        more.combine(big);
        System.out.println(more.getCount() + " " + more.getMax() + " " + more.getMin() + " " + more.getSum());
        System.out.println(sales.stream().mapToDouble(x -> x.count() * x.price()).summaryStatistics().getMax());
    }
}
