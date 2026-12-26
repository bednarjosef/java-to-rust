import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.function.IntSupplier;

/** Orders of several kinds that many units share, and a run of each kind that asks its order for all it needs. */
public class OrdersWithRuns {
    abstract static class Order {
        final String name;

        Order(String name) {
            this.name = name;
        }

        abstract Run start();
    }

    abstract static class Run {
        final Order order;

        Run(Order order) {
            this.order = order;
        }

        abstract boolean step(Unit unit);
    }

    static final class Timer extends Order {
        private final List<Integer> intervals;
        private final int rounds;
        private final Order then;
        private final IntSupplier faster;

        Timer(String name, List<Integer> intervals, int rounds, Order then, IntSupplier faster) {
            super(name);
            this.intervals = intervals;
            this.rounds = rounds;
            this.then = then;
            this.faster = faster;
        }

        @Override
        Run start() {
            return new TimerRun();
        }

        private final class TimerRun extends Run {
            private int progress;
            private int done;

            TimerRun() {
                super(Timer.this);
            }

            @Override
            boolean step(Unit unit) {
                if (done >= rounds) {
                    return true;
                }
                int interval = intervals.get(Math.min(done, intervals.size() - 1));
                boolean quick = faster != null && faster.getAsInt() > 0;
                progress += quick ? 2 : 1;
                if (progress >= interval) {
                    if (then != null) {
                        unit.begin(then);
                    }
                    unit.say(name + " rings " + (done + 1) + " of " + rounds);
                    done++;
                    progress -= interval;
                }
                return done >= rounds;
            }
        }
    }

    static final class Walk extends Order {
        private final int speed;
        private final int distance;
        private final String goal;

        Walk(String name, int speed, int distance, String goal) {
            super(name);
            this.speed = speed;
            this.distance = distance;
            this.goal = goal;
        }

        @Override
        Run start() {
            return new WalkRun();
        }

        private final class WalkRun extends Run {
            private int walked;

            WalkRun() {
                super(Walk.this);
            }

            @Override
            boolean step(Unit unit) {
                walked += speed;
                unit.place += speed;
                if (walked >= distance) {
                    unit.say(name + " reaches " + goal + " at " + unit.place);
                    return true;
                }
                unit.tired += speed > 2 ? 2 : 1;
                return false;
            }
        }
    }

    static final class Unit {
        final String name;
        final List<Run> runs = new ArrayList<>();
        final World world;
        int place;
        int tired;

        Unit(String name, World world) {
            this.name = name;
            this.world = world;
        }

        void begin(Order order) {
            runs.add(order.start());
            world.begun.merge(order.name, 1, Integer::sum);
        }

        void say(String text) {
            world.lines.add(name + ": " + text);
        }

        void step() {
            int count = runs.size();
            List<Run> over = new ArrayList<>();
            for (int i = 0; i < count; i++) {
                Run run = runs.get(i);
                if (run.step(this)) {
                    over.add(run);
                }
            }
            runs.removeAll(over);
        }
    }

    static final class World {
        final Map<String, Integer> begun = new HashMap<>();
        final List<String> lines = new ArrayList<>();
        final List<Unit> units = new ArrayList<>();
        int time;
    }

    /** What a walk is about, asked for one by one. */
    static String road(Order order) {
        Walk walk = (Walk) order;
        int days = Math.max(walk.distance / walk.speed, 1);
        return walk.name + " to " + walk.goal + ": " + days + " at " + Math.min(walk.speed, 9);
    }

    public static void main(String[] args) {
        World world = new World();
        Order home = new Walk("home", 3, 9, "the gate");
        Order patrol = new Walk("patrol", 2, 6, "the wall");
        Order bell = new Timer("bell", List.of(4, 2, 5), 3, patrol, () -> world.time > 6 ? 1 : 0);
        Order alarm = new Timer("alarm", List.of(3), 2, home, null);
        Map<String, Order> orders = new HashMap<>();
        for (Order order : List.of(home, patrol, bell, alarm)) {
            orders.put(order.name, order);
        }
        for (String name : List.of("Ada", "Ben", "Cleo")) {
            world.units.add(new Unit(name, world));
        }
        world.units.get(0).begin(orders.get("bell"));
        world.units.get(1).begin(orders.get("alarm"));
        world.units.get(2).begin(orders.get("bell"));
        world.units.get(2).begin(orders.get("home"));
        for (world.time = 0; world.time < 24; world.time++) {
            for (Unit unit : world.units) {
                unit.step();
            }
        }
        for (String line : world.lines) {
            System.out.println(line);
        }
        System.out.println(road(home) + ", " + road(patrol));
        for (Unit unit : world.units) {
            System.out.println(unit.name + " is at " + unit.place + ", tired " + unit.tired + ", left " + unit.runs.size());
        }
        System.out.println(world.begun.get("patrol") + " " + world.begun.get("home") + " " + world.begun.get("bell"));
    }
}
