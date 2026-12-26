import java.util.*;

/** Parts that are found by names of 128 bits. */
public class NamedParts {
    record Part(UUID id, String name) {}

    static final class Store {
        private final Map<UUID, Part> parts = new HashMap<>();
        private final List<UUID> order = new ArrayList<>();

        UUID add(String id, String name) {
            UUID key = id == null ? UUID.randomUUID() : UUID.fromString(id);
            parts.put(key, new Part(key, name));
            order.add(key);
            return key;
        }

        Part find(UUID key) { return parts.get(key); }

        String text() {
            StringBuilder out = new StringBuilder();
            for (UUID key : order) out.append(key).append('=').append(parts.get(key).name()).append('\n');
            return out.toString();
        }
    }

    public static void main(String[] args) {
        Store store = new Store();
        UUID wheel = store.add("123e4567-e89b-12d3-a456-426614174000", "wheel");
        store.add("00000000-0000-0001-0000-000000000002", "axle");
        System.out.print(store.text());
        System.out.println(store.find(wheel).name() + " " + wheel.version() + " " + wheel.equals(UUID.fromString("123E4567-E89B-12D3-A456-426614174000")));
        UUID own = store.add(null, "bolt");
        System.out.println(own.toString().length() + " " + own.version() + " " + store.find(own).name());
        UUID made = new UUID(1L, 2L);
        System.out.println(made + " " + store.find(made).name() + " " + made.getMostSignificantBits() + " " + made.getLeastSignificantBits());
        try {
            store.add("wheel", "again");
        } catch (IllegalArgumentException e) {
            System.out.println(e.getMessage());
        }
        List<UUID> all = new ArrayList<>(List.of(wheel, made));
        Collections.sort(all);
        System.out.println(all);
    }
}
