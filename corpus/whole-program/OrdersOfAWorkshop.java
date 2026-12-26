import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.TreeMap;

/// A workshop that does its orders in one long method, each kind of order in a long case of its own.
public class OrdersOfAWorkshop {
    sealed interface Order permits Cut, Paint, Join, Ship, Rest {}

    record Cut(String from, int length, int times) implements Order {}

    record Paint(String part, String color, int coats) implements Order {}

    record Join(List<String> parts, String into) implements Order {}

    record Ship(String part, String to) implements Order {}

    record Rest() implements Order {}

    static class NoSuchPart extends Exception {
        NoSuchPart(String message) {
            super(message);
        }
    }

    static class Workshop {
        final Map<String, Integer> lengths = new TreeMap<>();
        final Map<String, String> colors = new HashMap<>();
        final List<String> log = new ArrayList<>();
        int paint = 40;
        int waste;
        int money = 100;
        int hours;

        int length(String part) throws NoSuchPart {
            Integer length = lengths.get(part);
            if (length == null) {
                throw new NoSuchPart("no " + part);
            }
            return length;
        }

        /// Does an order and says how many hours it took.
        int work(Order order, Map<String, Integer> shipped) throws NoSuchPart {
            int before = hours;
            int tired = hours > 30 ? 2 : 1;
            log.add("order " + log.size() + " after " + before + " hours");
            switch (order) {
                case Cut(String from, int length, int times) -> {
                    int left = length(from);
                    int done = 0;
                    for (int i = 0; i < times; i++) {
                        if (left < length) {
                            log.add("only " + done + " of " + times + " from " + from);
                            break;
                        }
                        left -= length;
                        done++;
                        lengths.put(from + "/" + lengths.size(), length);
                    }
                    if (left < 3) {
                        waste += left;
                        lengths.remove(from);
                        colors.remove(from);
                        log.add("threw away " + left + " of " + from);
                    } else {
                        lengths.put(from, left);
                    }
                    hours += done * tired;
                }
                case Paint(String part, String color, int coats) -> {
                    int area = length(part) * 2 + 1;
                    int needed = area * coats;
                    if (needed > paint) {
                        int price = (needed - paint) * 2;
                        if (price > money) {
                            log.add("no money for " + color + " paint");
                            hours++;
                            return hours - before;
                        }
                        money -= price;
                        paint = needed;
                        log.add("bought paint for " + price);
                    }
                    paint -= needed;
                    String old = colors.put(part, color);
                    if (old != null && !old.equals(color)) {
                        log.add(part + " was " + old + " and is " + color);
                        hours += tired;
                    }
                    hours += coats * tired;
                }
                case Join(List<String> parts, String into) -> {
                    int whole = 0;
                    String color = null;
                    boolean alike = true;
                    for (String part : parts) {
                        whole += length(part);
                        String other = colors.get(part);
                        if (color == null) {
                            color = other;
                        } else if (!color.equals(other)) {
                            alike = false;
                        }
                    }
                    for (String part : parts) {
                        lengths.remove(part);
                        colors.remove(part);
                    }
                    lengths.put(into, whole);
                    if (alike && color != null) {
                        colors.put(into, color);
                        log.add(into + " is " + color + " all over");
                    }
                    hours += parts.size() * tired;
                    log.add("joined " + parts.size() + " parts into " + into + " of " + whole);
                }
                case Ship(String part, String to) -> {
                    int length = length(part);
                    int price = length * (colors.containsKey(part) ? 5 : 3);
                    money += price;
                    lengths.remove(part);
                    int already = shipped.getOrDefault(to, 0);
                    shipped.put(to, already + price);
                    if (already == 0) {
                        log.add("a first part for " + to);
                        hours += tired;
                    }
                    if (already > 50) {
                        money -= 5;
                        log.add(to + " gets 5 off");
                    }
                    log.add("shipped " + part + " to " + to + " for " + price);
                }
                case Rest() -> hours += 8;
            }
            if (hours - before > 5) {
                log.add("that took long");
            }
            return hours - before;
        }
    }

    public static void main(String[] args) {
        Workshop shop = new Workshop();
        shop.lengths.put("oak", 20);
        shop.lengths.put("elm", 13);
        shop.lengths.put("fir", 7);
        List<Order> orders = new ArrayList<>();
        orders.add(new Cut("oak", 6, 2));
        orders.add(new Paint("elm", "red", 1));
        orders.add(new Cut("elm", 4, 5));
        orders.add(new Paint("fir", "blue", 2));
        orders.add(new Paint("oak", "blue", 1));
        orders.add(new Join(List.of("fir", "oak"), "table"));
        orders.add(new Rest());
        orders.add(new Paint("oak/3", "green", 12));
        orders.add(new Ship("table", "Anna"));
        orders.add(new Rest());
        orders.add(new Ship("table", "Bert"));
        orders.add(new Paint("oak/4", "white", 1));
        orders.add(new Paint("oak/4", "black", 1));
        orders.add(new Ship("oak/4", "Anna"));
        orders.add(new Ship("oak/3", "Anna"));
        Map<String, Integer> shipped = new TreeMap<>();
        for (Order order : orders) {
            try {
                int hours = shop.work(order, shipped);
                System.out.println(hours + " hours, " + shop.money + " left");
            } catch (NoSuchPart e) {
                System.out.println("cannot: " + e.getMessage());
            }
        }
        for (String line : shop.log) {
            System.out.println(line);
        }
        System.out.println(shop.lengths + " " + shipped + " " + shop.waste + " " + shop.paint);
    }
}
