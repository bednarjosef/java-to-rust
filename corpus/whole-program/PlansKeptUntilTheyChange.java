import java.util.ArrayList;
import java.util.List;
import java.util.function.BooleanSupplier;
import java.util.function.IntSupplier;

/// Plans that are made when somebody first asks for them, and again when what they are about has
/// changed. Each has functions that know the unit that it is for.
public class PlansKeptUntilTheyChange {
    record Plan(int team, boolean moves, int step, BooleanSupplier tired, Runnable rest, IntSupplier seen) {
        static Plan of(int team) {
            return new Plan(team, true, 0, () -> false, () -> {}, () -> 0);
        }
    }

    abstract static class Unit {
        final World world;
        final int side;
        int count;

        Unit(World world, int side) {
            this.world = world;
            this.side = side;
        }

        abstract void step();
    }

    static class Walker extends Unit {
        private Plan plan;
        private boolean planMoves;
        private int planStep;
        private boolean moving;

        Walker(World world, int side) {
            super(world, side);
        }

        private boolean tired() {
            return count > 3;
        }

        private void rest() {
            count -= 2;
            world.log.add("walker " + side + " rests");
        }

        private int seen() {
            return world.log.size();
        }

        private Plan plan() {
            boolean moves = moving;
            int step = world.scale * 5;
            if (plan == null || planMoves != moves || planStep != step) {
                plan = makePlan(moves, step);
                planMoves = moves;
                planStep = step;
            }
            return plan;
        }

        private Plan makePlan(boolean moves, int step) {
            Plan first = Plan.of(side & 1);
            world.made++;
            return new Plan(first.team(), moves, step, this::tired, this::rest, this::seen);
        }

        @Override
        void step() {
            count++;
            moving = count % 2 == 0;
            Plan now = plan();
            world.visit(this, now);
            world.visit(this, plan());
        }
    }

    static class Tower extends Unit {
        private Plan plan;

        Tower(World world, int side) {
            super(world, side);
        }

        @Override
        void step() {
            if (plan == null) {
                plan = Plan.of(side);
            }
            world.visit(this, plan);
            world.scale = 3;
        }
    }

    static class World {
        final List<Unit> units = new ArrayList<>();
        final List<String> log = new ArrayList<>();
        int scale = 2;
        int made;

        void visit(Unit unit, Plan plan) {
            if (plan.tired().getAsBoolean()) {
                plan.rest().run();
            }
            log.add(unit.side + " " + plan.team() + " " + plan.moves() + " " + plan.step() + " " + plan.seen().getAsInt());
        }
    }

    public static void main(String[] args) {
        World world = new World();
        world.units.add(new Walker(world, 0));
        world.units.add(new Tower(world, 1));
        world.units.add(new Walker(world, 3));
        for (int i = 0; i < 5; i++) {
            for (Unit unit : world.units) {
                unit.step();
            }
        }
        for (String line : world.log) {
            System.out.println(line);
        }
        System.out.println(world.made + " plans");
    }
}
