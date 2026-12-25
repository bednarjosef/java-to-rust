package shop.app;

import java.util.*;
import java.util.function.*;
import shop.model.*;
import shop.report.Report;
import shop.store.Store;

public class Main {
    private static final String HELP = """
            usage: shop
              "buy" NAME \
            COUNT
            """;

    static String describe(Item item) {
        return switch (item) {
            case Item.Book(String name, long cents, int pages) when pages > 500 -> name + " is long";
            case Item.Book b -> b.name() + " has " + b.pages() + " pages";
            case Item.Food f when f.cents() == 0 -> f.name() + " is free";
            case Item.Food f -> f.name() + " keeps " + f.days() + " days";
            case Item.Bundle(var name, var parts) -> name + " of " + parts.size();
        };
    }

    static <K, V extends Comparable<V>> K best(Map<K, V> of) {
        K best = null;
        V most = null;
        for (Map.Entry<K, V> e : of.entrySet()) {
            if (most == null || e.getValue().compareTo(most) > 0) {
                best = e.getKey();
                most = e.getValue();
            }
        }
        return best;
    }

    static int firstPair(int[] of, int sum) {
        outer:
        for (int i = 0; i < of.length; i++) {
            for (int j = i + 1; j < of.length; j++) {
                if (of[i] > sum) {
                    continue outer;
                }
                if (of[i] + of[j] == sum) {
                    return i * 10 + j;
                }
            }
        }
        return -1;
    }

    public static void main(String[] args) {
        Item.Book java = new Item.Book("Java", 4599, 800);
        Item.Book poems = new Item.Book("Poems", 1250, 90);
        Item.Food bread = new Item.Food("Bread", 299, 3);
        Store store = new Store().add(java, "A1", 2).add(poems, "A2", 5).add(bread, "C1", 12)
                .add(Item.free("Water"), "C2", 40).add(new Item.Bundle("Picnic", List.of(bread, poems)), "B1", 1);
        System.out.print(HELP);
        for (Item i : store) {
            System.out.println(describe(i));
        }
        System.out.print(Report.prices(store).write());
        System.out.print(Report.kinds(store).write());
        Map<String, Integer> sold = new LinkedHashMap<>();
        BiFunction<String, Integer, Boolean> buy = (name, n) -> {
            boolean ok = store.take(name, n);
            if (ok) {
                sold.merge(name, n, Integer::sum);
            }
            return ok;
        };
        System.out.println(buy.apply("Bread", 5) + " " + buy.apply("Java", 3) + " " + buy.apply("Bread", 4) + " " + buy.apply("Poems", 1));
        System.out.println(sold + " best " + best(sold));
        System.out.println(store.place("Bread").map(p -> "at " + p).orElse("nowhere") + ", "
                + store.place("Tea").map(p -> "at " + p).orElse("nowhere"));
        System.out.println(firstPair(new int[] {9, 4, 3, 1, 5}, 8));
        try {
            new Item.Book("Empty", 1, 0);
        } catch (IllegalArgumentException e) {
            System.out.println(e.getMessage());
        }
    }
}
