package shop.model;

public sealed interface Item permits Item.Book, Item.Food, Item.Bundle {
    String name();

    long cents();

    default String label() {
        return "%s (%s)".formatted(name(), Money.show(cents()));
    }

    static Item free(String name) {
        return new Food(name, 0, 1);
    }

    record Book(String name, long cents, int pages) implements Item {
        public Book {
            if (pages <= 0) {
                throw new IllegalArgumentException("no pages in " + name);
            }
        }
    }

    record Food(String name, long cents, int days) implements Item {
    }

    record Bundle(String name, java.util.List<Item> parts) implements Item {
        @Override
        public long cents() {
            return parts.stream().mapToLong(Item::cents).sum() * 9 / 10;
        }
    }
}
