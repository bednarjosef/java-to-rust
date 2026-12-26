import java.util.ArrayList;
import java.util.List;

/** Parts that keep what they are a part of, and ask it only for what never changes. */
public class PartsAndOwners {
    enum Side { LEFT, RIGHT }

    interface Lookup {
        int value(String name);
    }

    /** Knows its unit for two of its fields. */
    static class Weapon {
        private final Unit unit;
        private int shots;

        Weapon(Unit unit, int shots) {
            this.unit = unit;
            this.shots = shots;
        }

        String fire() {
            if (shots == 0) {
                return "#" + unit.id + " is out";
            }
            shots--;
            return "#" + unit.id + " fires " + (unit.side == Side.LEFT ? "right" : "left");
        }
    }

    static class Unit {
        final int id;
        final Side side;
        final Weapon weapon;
        int health;

        Unit(int id, Side side, int shots) {
            this.id = id;
            this.side = side;
            this.weapon = new Weapon(this, shots);
            this.health = 10 * id;
        }
    }

    /** What its own part asks is what it was given itself. */
    static class Binding {
        private final Unit unit;
        private final Lookup lookup;
        private int asked;

        Binding(Unit unit) {
            this.unit = unit;
            this.lookup = new Lookup() {
                @Override
                public int value(String name) {
                    if (name.equals("health")) {
                        return Binding.this.unit.health;
                    }
                    return name.length() * Binding.this.unit.id;
                }
            };
        }

        int ask(String name) {
            asked++;
            return lookup.value(name) + asked;
        }
    }

    /** Keeps the order for its number, which it has before anything else. */
    static class Order {
        private final int number;
        private final List<Line> lines = new ArrayList<>();

        Order(int number) {
            this.number = number;
        }

        class Line {
            final String what;

            Line(String what) {
                this.what = what;
            }

            @Override
            public String toString() {
                return number + "/" + what;
            }
        }

        void add(String what) {
            lines.add(new Line(what));
        }
    }

    public static void main(String[] args) {
        List<Unit> units = new ArrayList<>();
        for (int i = 1; i <= 3; i++) {
            units.add(new Unit(i, i % 2 == 0 ? Side.LEFT : Side.RIGHT, i - 1));
        }
        List<Binding> bindings = new ArrayList<>();
        for (Unit unit : units) {
            bindings.add(new Binding(unit));
        }
        for (int round = 0; round < 3; round++) {
            for (Unit unit : units) {
                System.out.println(unit.weapon.fire());
                unit.health -= round;
            }
            for (Binding binding : bindings) {
                System.out.println(binding.ask("health") + " " + binding.ask("name"));
            }
        }
        List<Order> orders = new ArrayList<>();
        for (int i = 0; i < 2; i++) {
            Order order = new Order(7 + i);
            order.add("bolts");
            order.add("nuts");
            orders.add(order);
        }
        for (Order order : orders) {
            System.out.println(order.lines);
        }
    }
}
