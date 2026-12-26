import java.util.ArrayList;
import java.util.List;

/**
 * Tasks of many kinds, each with a plan of its own that never changes. A run of a task is an object of
 * an inner class, which asks the task around it for nothing but the plan.
 */
public class TasksOfAGarden {
    record WaterPlan(int litres, int pause, int rounds) {}

    record MowPlan(int width, int rows, String pattern) {}

    record PrunePlan(int height, List<String> trees) {}

    abstract static class Task {
        final String name;

        Task(String name) {
            this.name = name;
        }

        abstract Run start(Garden garden);
    }

    abstract static class Run {
        final Task task;
        int age;

        Run(Task task) {
            this.task = task;
        }

        abstract boolean step();
    }

    static final class Garden {
        final String owner;
        int water;
        int grass;
        final List<Run> runs = new ArrayList<>();

        Garden(String owner, int grass) {
            this.owner = owner;
            this.grass = grass;
        }

        void begin(Task task) {
            runs.add(task.start(this));
        }

        void step() {
            List<Run> done = new ArrayList<>();
            for (Run run : runs) {
                run.age++;
                if (!run.step()) {
                    done.add(run);
                    System.out.println("  " + run.task.name + " is done after " + run.age);
                }
            }
            runs.removeAll(done);
        }
    }

    static final class Watering extends Task {
        private final WaterPlan plan;

        Watering(String name, WaterPlan plan) {
            super(name);
            this.plan = plan;
        }

        @Override
        Run start(Garden garden) {
            return new Flow(garden);
        }

        private final class Flow extends Run {
            private final Garden garden;
            private int left = plan.rounds();
            private int wait;

            Flow(Garden garden) {
                super(Watering.this);
                this.garden = garden;
            }

            @Override
            boolean step() {
                if (wait > 0) {
                    wait--;
                    return true;
                }
                garden.water += plan.litres();
                wait = plan.pause();
                left--;
                return left > 0;
            }
        }
    }

    static final class Mowing extends Task {
        private final MowPlan plan;

        Mowing(String name, MowPlan plan) {
            super(name);
            this.plan = plan;
        }

        @Override
        Run start(Garden garden) {
            return new Lanes(garden);
        }

        private final class Lanes extends Run {
            private final Garden garden;
            private int row;

            Lanes(Garden garden) {
                super(Mowing.this);
                this.garden = garden;
            }

            @Override
            boolean step() {
                garden.grass -= plan.width();
                row++;
                if (row == plan.rows()) {
                    System.out.println("  " + plan.pattern() + " in the grass of " + garden.owner);
                }
                return row < plan.rows();
            }
        }
    }

    static final class Pruning extends Task {
        private final PrunePlan plan;

        Pruning(String name, PrunePlan plan) {
            super(name);
            this.plan = plan;
        }

        @Override
        Run start(Garden garden) {
            return new Ladder();
        }

        private final class Ladder extends Run {
            private int at;

            Ladder() {
                super(Pruning.this);
            }

            @Override
            boolean step() {
                String tree = plan.trees().get(at);
                System.out.println("  " + tree + " is cut at " + plan.height());
                at++;
                return at < plan.trees().size();
            }
        }
    }

    /** The bell rings before the tower that it hangs in is complete: it has to ask the tower each time. */
    static final class Tower {
        final Bell bell;
        final int height;

        Tower(int height) {
            this.bell = new Bell(this);
            this.bell.ring();
            this.height = height;
        }
    }

    static final class Bell {
        private final Tower tower;
        private int rings;

        Bell(Tower tower) {
            this.tower = tower;
        }

        void ring() {
            rings++;
            System.out.println("ring " + rings + " at " + tower.height);
        }
    }

    public static void main(String[] args) {
        Garden garden = new Garden("Ada", 40);
        List<Task> tasks = new ArrayList<>();
        tasks.add(new Watering("beds", new WaterPlan(7, 1, 3)));
        tasks.add(new Mowing("lawn", new MowPlan(4, 4, "stripes")));
        tasks.add(new Pruning("orchard", new PrunePlan(3, List.of("apple", "pear", "plum"))));
        tasks.add(new Watering("pots", new WaterPlan(1, 0, 2)));
        for (int tick = 0; tick < 9; tick++) {
            if (tick < tasks.size()) {
                garden.begin(tasks.get(tick));
            }
            System.out.println("tick " + tick + ", " + garden.runs.size() + " at work");
            garden.step();
        }
        garden.begin(tasks.get(0));
        garden.step();
        System.out.println(garden.water + " litres, " + garden.grass + " of grass");
        Tower tower = new Tower(12);
        tower.bell.ring();
    }
}
