import java.util.ArrayList;
import java.util.List;

/** Objects with many fields that begin with the same values in nearly every place that makes them. */
public class ManyFieldsMostlyEmpty {
    static final class Order {
        final String customer;
        final int amount;
        int side = 1;
        int paid;
        int reminders;
        boolean shipped;
        boolean late;
        String note;
        final List<Integer> parcels = new ArrayList<>();

        Order(String customer, int amount) {
            this.customer = customer;
            this.amount = amount;
        }

        static Order refund(String customer, int amount) {
            Order order = new Order(customer, amount);
            order.side = -1;
            return order;
        }

        static Order express(String customer, int amount) {
            Order order = new Order(customer, amount);
            order.shipped = true;
            order.note = "express";
            return order;
        }

        static Order sample(String customer) {
            return new Order(customer, 0);
        }

        void pay(int sum) {
            paid += sum * side;
            if (paid < amount) {
                reminders++;
                late = reminders > 1;
            }
        }

        void pack(int parcel) {
            parcels.add(parcel);
            shipped = parcels.size() * 10 >= amount;
        }

        String line() {
            String text = customer + " " + amount * side + " paid " + paid + " parcels " + parcels;
            if (shipped) {
                text += " shipped";
            }
            if (late) {
                text += " late after " + reminders;
            }
            return note == null ? text : text + " (" + note + ")";
        }
    }

    public static void main(String[] args) {
        List<Order> orders = new ArrayList<>();
        orders.add(new Order("ann", 20));
        orders.add(Order.refund("bob", 15));
        orders.add(Order.express("cid", 30));
        orders.add(Order.sample("dee"));
        orders.add(new Order("eve", 45));
        for (int round = 1; round <= 3; round++) {
            for (Order order : orders) {
                order.pay(round * 7);
                if (round != 2) {
                    order.pack(round);
                }
            }
        }
        for (Order order : orders) {
            System.out.println(order.line());
        }
    }
}
