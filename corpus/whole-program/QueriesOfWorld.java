import java.util.*;

public class QueriesOfWorld {
    interface Queries {
        static Queries standard() {
            return new Queries() {};
        }

        default int avatars() {
            return 2;
        }

        default boolean accepted(Unit target, int amount) {
            return false;
        }
    }

    static final class WorldQueries implements Queries {
        private final World world;

        WorldQueries(World world) {
            this.world = world;
        }

        @Override
        public boolean accepted(Unit target, int amount) {
            return world.unit(target.id).life <= amount;
        }
    }

    static final class Unit {
        final int id;
        int life;
        Unit target;
        final Chain chain;
        final World world;

        Unit(World world, int id, int life) {
            this.world = world;
            this.id = id;
            this.life = life;
            this.chain = new Chain(this, world.queries);
        }

        void step() {
            target = chain.next();
            if (target != null) {
                target.life -= 3;
            }
        }
    }

    static final class Chain {
        private final Unit owner;
        private final Queries queries;

        Chain(Unit owner, Queries queries) {
            this.owner = owner;
            this.queries = queries;
        }

        Unit next() {
            for (Unit u : owner.world.units) {
                if (valid(owner, u, 3, queries)) {
                    return u;
                }
            }
            return null;
        }
    }

    static boolean valid(Unit owner, Unit target, int amount, Queries queries) {
        if (owner == target || target.life <= 0) {
            return false;
        }
        if (queries.avatars() > 2 && target.id == 0) {
            return false;
        }
        return amount == 0 || !queries.accepted(target, amount);
    }

    static final class World {
        final List<Unit> units = new ArrayList<>();
        final Queries queries = new WorldQueries(this);
        int tick;

        Unit unit(int id) {
            return units.get(id);
        }

        void step() {
            tick++;
            for (Unit u : units) {
                u.step();
            }
        }
    }

    public static void main(String[] args) {
        World world = new World();
        for (int i = 0; i < 4; i++) {
            world.units.add(new Unit(world, i, 10 + 4 * i));
        }
        for (int i = 0; i < 6; i++) {
            world.step();
            int free = 0;
            for (Unit u : world.units) {
                free += valid(world.units.get(0), u, 0, Queries.standard()) ? 1 : 0;
                System.out.print(u.life + " ");
            }
            System.out.println(world.tick + " " + free);
        }
    }
}
