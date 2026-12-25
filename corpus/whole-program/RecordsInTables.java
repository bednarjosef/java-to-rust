import java.util.HashMap;
import java.util.List;
import java.util.Map;

/** Tables of records that are written out, some with constructors that check them. */
public class RecordsInTables {
    record Entry(String name, int id, int least, int most) {}
    record Range(double from, double to, Entry of) {}
    enum Kind { SMALL, BIG }
    record Item(String name, Kind kind, int price) {
        Item {
            if (name == null || name.isEmpty()) {
                throw new IllegalArgumentException("name");
            }
            if (price < 0 || name.length() > 10) {
                throw new IllegalArgumentException("price of " + name);
            }
        }
    }

    static Item made(String name, int price) {
        return new Item(name, Kind.SMALL, price);
    }

    static final List<Entry> ALL = List.of(
        new Entry("x", 0, 0, 0),
        new Entry("y", 1, 0, 0),
        new Entry("hp", 2, 0, 1),
        new Entry("in_range", 3, 1, 1));
    static final Entry NONE = new Entry("none", -1, 0, 0);
    static final Item[] ITEMS = { new Item("rope", Kind.BIG, 3), new Item("nail", Kind.SMALL, 1) };
    static final Map<String, Entry> BY_NAME = new HashMap<>();
    static final Map<String, Item> STOCK = Map.of("rope", new Item("rope", Kind.BIG, 3), "nut", new Item("nut", Kind.SMALL, 2));

    static {
        for (Entry e : ALL) BY_NAME.put(e.name(), e);
    }

    static Entry find(String name) { return BY_NAME.getOrDefault(name, NONE); }

    static boolean takes(String name, int n) {
        for (Entry e : ALL) if (e.name().equals(name)) return e.least() <= n && n <= e.most();
        return false;
    }

    static int price(String name) {
        Item item = STOCK.get(name);
        return item == null ? -1 : item.price() * (item.kind() == Kind.BIG ? 10 : 1);
    }

    public static void main(String[] args) {
        System.out.println(find("hp") + " " + find("what").id() + " " + takes("hp", 1) + " " + takes("x", 1));
        try {
            System.out.println(made("screw", 4) + " " + made("tack", find("none").id()));
        } catch (IllegalArgumentException e) {
            System.out.println(e.getMessage());
        }
        int sum = 0;
        for (Item i : ITEMS) sum += i.price() * (i.kind() == Kind.BIG ? 2 : 1);
        System.out.println(sum + " " + ALL.size() + " " + ITEMS[1].name() + " " + price("rope") + price("nut") + price("x"));
    }
}
