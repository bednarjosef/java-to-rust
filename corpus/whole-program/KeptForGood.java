import java.util.*;

/** Objects that keep what they are made with, in a world where most else changes. */
public class KeptForGood {
    enum Side { RED, BLUE }

    static final class Body {
        final int id; final Side side; int x, y, health; Body carrier;
        Body(int id, Side side, int x, int y, int health) { this.id = id; this.side = side; this.x = x; this.y = y; this.health = health; }
        boolean isAlive() { return health > 0; }
    }

    static final class Unit {
        final String name; final Body body; Unit target; final List<Order> orders = new ArrayList<>(); int hits;
        Unit(String name, Body body) { this.name = name; this.body = body; }
    }

    static final class Order {
        final Unit owner; final int reach; Unit goal; int left;
        Order(Unit owner, Unit goal, int reach, int left) { this.owner = owner; this.goal = goal; this.reach = reach; this.left = left; }

        boolean step(Arena arena) {
            owner.body.x += Integer.signum(goal.body.x - owner.body.x);
            owner.body.y += Integer.signum(goal.body.y - owner.body.y);
            int far = Math.abs(owner.body.x - goal.body.x) + Math.abs(owner.body.y - goal.body.y);
            if (far <= reach) {
                goal.body.health -= owner.body.id + 1;
                owner.hits++;
                arena.log(owner.name + " hits " + goal.name + " for " + (owner.body.id + 1) + ", " + goal.body.health + " left");
                if (!goal.body.isAlive()) {
                    arena.log(goal.name + " falls");
                    goal = arena.next(owner);
                }
            }
            left--;
            return left > 0 && goal != null && owner.body.isAlive();
        }
    }

    static final class Arena {
        final List<Unit> units = new ArrayList<>(); final List<Order> orders = new ArrayList<>(); int lines;
        void log(String text) { lines++; System.out.println(lines + ": " + text); }

        Unit add(String name, Side side, int x, int y, int health) {
            Unit u = new Unit(name, new Body(units.size(), side, x, y, health));
            units.add(u);
            return u;
        }

        Unit next(Unit of) {
            Unit best = null;
            for (Unit u : units) {
                if (u.body.side != of.body.side && u.body.isAlive() && (best == null || u.body.health < best.body.health)) { best = u; }
            }
            of.target = best;
            return best;
        }

        void order(Unit u, int reach) {
            Unit goal = next(u);
            if (goal != null) { Order o = new Order(u, goal, reach, 12); orders.add(o); u.orders.add(o); }
        }

        void swap(Unit a, Unit b) {
            int x = a.body.x; a.body.x = b.body.x; b.body.x = x;
            a.body.carrier = b.body; b.body.carrier = a.body;
        }

        void run() {
            for (int i = 0; i < 12; i++) { orders.removeIf(o -> !o.step(this)); }
        }
    }

    public static void main(String[] args) {
        Arena arena = new Arena();
        Unit a = arena.add("ant", Side.RED, 0, 0, 5), b = arena.add("bee", Side.BLUE, 4, 1, 4);
        Unit c = arena.add("cat", Side.RED, 1, 6, 9), d = arena.add("dog", Side.BLUE, 7, 7, 3);
        arena.order(a, 1); arena.order(b, 2); arena.order(c, 1); arena.order(d, 3);
        arena.swap(a, c);
        arena.run();
        for (Unit u : arena.units) {
            System.out.println(u.name + " " + u.body.x + "," + u.body.y + " " + u.body.health + " " + u.hits + " " + u.orders.size()
                + " " + (u.target == null ? "-" : u.target.name) + " " + (u.body.carrier == null ? -1 : u.body.carrier.id));
        }
    }
}
