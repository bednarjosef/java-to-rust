import java.util.ArrayList;
import java.util.List;

/** Tests that give what they find a name, in the middle of conditions. */
public class NamedInTests {
    abstract static class Entity {
        final String name;
        Entity parent;
        final List<Entity> near = new ArrayList<>();

        Entity(String name) {
            this.name = name;
        }

        Entity parent() {
            return parent;
        }

        abstract int speed();
    }

    static class Unit extends Entity {
        int hits;

        Unit(String name) {
            super(name);
        }

        @Override
        int speed() {
            return 3 + hits;
        }
    }

    static class Tower extends Entity {
        int floors = 2;

        Tower(String name) {
            super(name);
        }

        @Override
        int speed() {
            return 0;
        }
    }

    /** What only units are made of here, so that a test for one always holds. */
    static class Order {
        final Unit owner;
        Entity target;
        int tried;

        Order(Unit owner) {
            this.owner = owner;
        }
    }

    static class Buffs {
        final Entity entity;
        int applied;
        Entity last;

        Buffs(Entity entity) {
            this.entity = entity;
        }

        Entity next() {
            last = last == null ? entity : last.parent();
            return last;
        }

        void apply(String buff, boolean riderTakes) {
            if (!riderTakes && entity instanceof Unit c && c.parent() != null) {
                System.out.println(buff + " is applied to " + entity.name + ", a rider");
                return;
            }
            if (applied > 1 && buff.length() > 2 && entity instanceof Unit u && u.hits > 1) {
                System.out.println(buff + " comes too late for " + u.name);
                return;
            } else if (applied > 0 && last instanceof Tower t && next() == null) {
                System.out.println(t.name + " was the last one, with " + t.floors);
            }
            applied++;
            for (Entity e : entity.near) {
                if (applied > 0 && e instanceof Unit u) {
                    u.hits++;
                }
            }
        }

        String lastUnit() {
            if (!(applied > 0 && next() instanceof Unit u)) {
                return "none";
            }
            return u.name;
        }
    }

    static String ownerOf(Order order) {
        Entity owner = order != null && order.owner instanceof Entity host && host.near.size() > 0 ? host.parent() : null;
        return owner == null ? "-" : owner.name;
    }

    static int speedOf(Order order) {
        return order.tried > 0 && order.owner instanceof Unit unit && order.target instanceof Unit aim
                ? unit.speed() + aim.speed()
                : -1;
    }

    static int depth(Entity from) {
        int n = 0;
        Entity at = from;
        while (n < 10 && at instanceof Unit u && u.parent() != null) {
            at = u.parent();
            n++;
        }
        return n;
    }

    static boolean same(Object a, Object b) {
        return a instanceof String s && b instanceof String t && s.length() == t.length()
                || a instanceof Integer i && b instanceof Integer j && i.intValue() == j.intValue();
    }

    public static void main(String[] args) {
        Unit giant = new Unit("Giant");
        Unit rider = new Unit("Rider");
        Tower tower = new Tower("Tower");
        rider.parent = giant;
        giant.parent = tower;
        giant.near.add(rider);
        rider.near.add(giant);
        tower.near.add(giant);
        List<Buffs> buffs = List.of(new Buffs(giant), new Buffs(rider), new Buffs(tower));
        for (int i = 0; i < 4; i++) {
            for (Buffs b : buffs) {
                b.apply("Rage" + i, i != 1);
                System.out.println(b.entity.name + ": " + b.applied + " " + b.lastUnit());
            }
        }
        Order order = new Order(rider);
        System.out.println(ownerOf(order) + " " + ownerOf(null) + " " + speedOf(order));
        order.tried++;
        order.target = tower;
        System.out.println(speedOf(order));
        order.target = giant;
        System.out.println(speedOf(order) + " " + depth(rider) + " " + depth(tower));
        System.out.println(same("a", "b") + " " + same(1, 2) + " " + same(3, 3) + " " + same("a", 1));
    }
}
