import java.math.BigDecimal;
import java.math.MathContext;
import java.math.RoundingMode;
import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;

/** Decimal numbers that are exact: sums of money, rates, and divisions that end or do not. */
public class ExactMoney {
    private static final BigDecimal HUNDRED = new BigDecimal(100);

    record Item(String name, int count, BigDecimal price) {
        BigDecimal total() {
            return price.multiply(BigDecimal.valueOf(count));
        }
    }

    static BigDecimal sum(List<Item> items) {
        return items.stream().map(Item::total).reduce(BigDecimal.ZERO, BigDecimal::add);
    }

    static BigDecimal percent(BigDecimal of, String rate) {
        return of.multiply(new BigDecimal(rate)).divide(HUNDRED, 2, RoundingMode.HALF_UP);
    }

    /** What is left of a loan after each of its payments. */
    static List<BigDecimal> payments(BigDecimal loan, BigDecimal monthly, BigDecimal rate) {
        List<BigDecimal> left = new ArrayList<>();
        BigDecimal rest = loan;
        while (rest.compareTo(BigDecimal.ZERO) > 0) {
            BigDecimal interest = rest.multiply(rate).setScale(2, RoundingMode.HALF_EVEN);
            rest = rest.add(interest).subtract(monthly).max(BigDecimal.ZERO);
            left.add(rest);
        }
        return left;
    }

    public static void main(String[] args) {
        List<Item> items = List.of(
                new Item("pen", 3, new BigDecimal("1.10")),
                new Item("book", 1, new BigDecimal("24.95")),
                new Item("clip", 250, new BigDecimal("0.015")));
        BigDecimal sum = sum(items);
        BigDecimal tax = percent(sum, "7.7");
        System.out.println(sum + " + " + tax + " = " + sum.add(tax));
        for (Item item : items) {
            System.out.printf("%-5s %8s%n", item.name(), item.total().setScale(2, RoundingMode.HALF_UP));
        }

        System.out.println(payments(new BigDecimal("1000"), new BigDecimal("300"), new BigDecimal("0.0125")));

        Map<String, BigDecimal> balances = new LinkedHashMap<>();
        for (String entry : "a:10.50 b:-3 a:0.25 b:3.00".split(" ")) {
            String[] parts = entry.split(":");
            balances.merge(parts[0], new BigDecimal(parts[1]), BigDecimal::add);
        }
        balances.forEach((name, balance) -> System.out.println(name + " " + balance + " " + balance.signum()));

        BigDecimal one = BigDecimal.ONE;
        System.out.println(one.divide(new BigDecimal("0.32")) + " " + one.divide(new BigDecimal(3), new MathContext(8)));
        try {
            System.out.println(one.divide(new BigDecimal(7)));
        } catch (ArithmeticException e) {
            System.out.println(e.getMessage());
        }
        BigDecimal small = new BigDecimal("0.00000012300");
        System.out.println(small + " " + small.stripTrailingZeros() + " " + small.toPlainString() + " " + small.precision());
        System.out.println(new BigDecimal("2.50").equals(new BigDecimal("2.5")) + " "
                + new BigDecimal("2.50").compareTo(new BigDecimal("2.5")) + " " + new BigDecimal(0.1));
        System.out.println(new BigDecimal("1E+3").add(one) + " " + new BigDecimal("12345.678").round(new MathContext(3))
                + " " + new BigDecimal("-7.5").remainder(new BigDecimal(2)) + " " + new BigDecimal("1.5").pow(3));
    }
}
