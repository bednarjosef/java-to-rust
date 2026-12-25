package shop.store;

import java.util.*;
import java.util.function.Predicate;
import shop.model.Item;

public class Store implements Iterable<Item> {
    public enum Kind {
        PAPER("p"), FRESH("f"), SET("s");

        private final String code;

        Kind(String code) {
            this.code = code;
        }

        public String code() {
            return code;
        }
    }

    private final Map<String, stock.model.Item> places = new TreeMap<>();
    private final List<Item> items = new ArrayList<>();
    private final Map<Kind, List<Item>> byKind = new EnumMap<>(Kind.class);

    public static Kind kindOf(Item item) {
        return switch (item) {
            case Item.Book b -> Kind.PAPER;
            case Item.Food f -> Kind.FRESH;
            case Item.Bundle b -> Kind.SET;
        };
    }

    public Store add(Item item, String shelf, int count) {
        items.add(item);
        places.put(item.name(), new stock.model.Item(shelf, count));
        byKind.computeIfAbsent(kindOf(item), k -> new ArrayList<>()).add(item);
        return this;
    }

    public Optional<stock.model.Item> place(String name) {
        return Optional.ofNullable(places.get(name));
    }

    public boolean take(String name, int n) {
        stock.model.Item place = places.get(name);
        if (place == null || place.count < n) {
            return false;
        }
        place.count -= n;
        return true;
    }

    public Map<Kind, List<Item>> byKind() {
        return Collections.unmodifiableMap(byKind);
    }

    public List<Item> matching(Predicate<? super Item> test) {
        List<Item> out = new ArrayList<>();
        for (Item i : this) {
            if (test.test(i)) {
                out.add(i);
            }
        }
        return out;
    }

    @Override
    public Iterator<Item> iterator() {
        return new Iterator<>() {
            private int at;

            @Override
            public boolean hasNext() {
                return at < items.size();
            }

            @Override
            public Item next() {
                return items.get(at++);
            }
        };
    }
}
