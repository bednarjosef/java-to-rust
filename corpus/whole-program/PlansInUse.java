import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

/** Plans that never change, which many running tasks hold while everything else changes. */
public class PlansInUse {
    interface Plan {
        String name();

        void start(Machine machine, Task task);

        default Plan next() {
            return null;
        }
    }

    static final class Wait implements Plan {
        private final String name;
        private final int ticks;

        Wait(String name, int ticks) {
            this.name = name;
            this.ticks = ticks;
        }

        @Override
        public String name() {
            return name;
        }

        @Override
        public void start(Machine machine, Task task) {
            task.left = ticks;
            machine.log(name + " waits " + ticks);
        }
    }

    static final class Work implements Plan {
        private final String name;
        private final List<Integer> parts;
        private final Plan next;

        Work(String name, List<Integer> parts, Plan next) {
            this.name = name;
            this.parts = parts;
            this.next = next;
        }

        @Override
        public String name() {
            return name;
        }

        @Override
        public void start(Machine machine, Task task) {
            for (int part : parts) {
                machine.produce(this, part);
            }
            task.left = parts.size();
        }

        @Override
        public Plan next() {
            return next;
        }
    }

    static final class Split implements Plan {
        private final List<Plan> plans;

        Split(List<Plan> plans) {
            this.plans = plans;
        }

        @Override
        public String name() {
            return "split in " + plans.size();
        }

        @Override
        public void start(Machine machine, Task task) {
            for (Plan plan : plans) {
                if (plan != task.plan) {
                    machine.add(plan);
                }
            }
        }
    }

    static final class Task {
        final int id;
        Plan plan;
        int left;

        Task(int id, Plan plan) {
            this.id = id;
            this.plan = plan;
        }
    }

    static final class Machine {
        private final List<Task> tasks = new ArrayList<>();
        private final List<Task> waiting = new ArrayList<>();
        private final Map<Plan, Integer> produced = new HashMap<>();
        private final List<String> lines = new ArrayList<>();
        private final Plan favourite;
        private int made;

        Machine(Plan favourite) {
            this.favourite = favourite;
        }

        void add(Plan plan) {
            Task task = new Task(++made, plan);
            waiting.add(task);
            if (plan == favourite) {
                log("the favourite, as task " + task.id);
            }
            plan.start(this, task);
        }

        void produce(Plan plan, int amount) {
            produced.merge(plan, amount, Integer::sum);
        }

        void log(String line) {
            lines.add(line);
        }

        void tick() {
            tasks.addAll(waiting);
            waiting.clear();
            for (Task task : tasks) {
                if (--task.left > 0) {
                    continue;
                }
                Plan next = task.plan.next();
                if (next != null) {
                    log(task.plan.name() + " goes on with " + next.name());
                    task.plan = next;
                    next.start(this, task);
                } else {
                    log(task.plan.name() + " ends");
                }
            }
            tasks.removeIf(task -> task.left <= 0);
        }
    }

    static String kind(Plan plan) {
        return switch (plan) {
            case Wait w -> "wait of " + w.ticks;
            case Work w when w.next != null -> "work with more after it";
            case Work w -> "work of " + w.parts;
            default -> plan instanceof Split s ? "split of " + s.plans.size() : "?";
        };
    }

    public static void main(String[] args) {
        Plan rest = new Wait("rest", 2);
        Plan build = new Work("build", List.of(3, 4), rest);
        Plan sameAsBuild = new Work("build", List.of(3, 4), rest);
        Plan paint = new Work("paint", List.of(5), null);
        Plan all = new Split(List.of(build, sameAsBuild, paint, build));
        Machine machine = new Machine(build);
        machine.add(all);
        for (int i = 0; i < 6; i++) {
            machine.tick();
        }
        for (String line : machine.lines) {
            System.out.println(line);
        }
        System.out.println("build " + machine.produced.get(build) + ", the same " + machine.produced.get(sameAsBuild)
            + ", paint " + machine.produced.get(paint) + ", rest " + machine.produced.get(rest));
        List<Plan> known = new ArrayList<>(List.of(rest, paint));
        System.out.println(known.contains(paint) + " " + known.contains(build) + " " + known.indexOf(paint));
        System.out.println((build == sameAsBuild) + " " + (build.next() == sameAsBuild.next()));
        for (Plan plan : List.of(rest, build, paint, all)) {
            System.out.println(kind(plan));
        }
    }
}
