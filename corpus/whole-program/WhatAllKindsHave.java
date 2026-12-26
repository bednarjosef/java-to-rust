import java.util.ArrayList;
import java.util.List;

/** Many kinds of a thing, each a record of its own, which all have a few of their parts in common. */
public class WhatAllKindsHave {
    record Row(String name, int delay, boolean once) {}

    interface Step {
        Row row();

        default int delay() {
            return row().delay();
        }

        default String name() {
            return row().name();
        }

        int run(Machine machine);
    }

    record Add(Row row, int amount) implements Step {
        @Override
        public int run(Machine machine) {
            machine.total += amount;
            return machine.total;
        }
    }

    record Times(Row row, int factor) implements Step {
        @Override
        public int run(Machine machine) {
            machine.total *= factor;
            return machine.total;
        }
    }

    record Keep(Row row, String under) implements Step {
        @Override
        public int run(Machine machine) {
            machine.kept.add(under + "=" + machine.total);
            return machine.kept.size();
        }
    }

    record Clear(Row row) implements Step {
        @Override
        public int run(Machine machine) {
            int was = machine.total;
            machine.total = 0;
            return was;
        }
    }

    record Say(Row row, String text, int times) implements Step {
        @Override
        public int run(Machine machine) {
            for (int i = 0; i < times; i++) {
                System.out.println("  " + text + " " + machine.total);
            }
            return times;
        }
    }

    static class Machine {
        int total;
        int clock;
        final List<String> kept = new ArrayList<>();
        final List<String> done = new ArrayList<>();

        void run(List<Step> steps) {
            for (Step step : steps) {
                if (step.row().once() && done.contains(step.name())) {
                    System.out.println(step.name() + " again: left out");
                    continue;
                }
                clock += step.delay();
                int gave = step.run(this);
                done.add(step.name());
                System.out.println(clock + ": " + step.name() + " gave " + gave);
            }
        }
    }

    static String line(Step step) {
        String what = switch (step) {
            case Add add -> "+" + add.amount();
            case Times times -> "x" + times.factor();
            case Keep keep -> "as " + keep.under();
            case Clear clear -> "to zero";
            case Say say -> say.times() + " times " + say.text();
            default -> "?";
        };
        return step.name() + " after " + step.delay() + ": " + what;
    }

    public static void main(String[] args) {
        Row add = new Row("add", 2, false);
        List<Step> steps = new ArrayList<>();
        steps.add(new Add(add, 5));
        steps.add(new Times(new Row("double", 1, true), 2));
        steps.add(new Keep(new Row("keep", 0, false), "first"));
        steps.add(new Say(new Row("say", 3, false), "now", 2));
        steps.add(new Clear(new Row("clear", 1, true)));
        steps.add(new Add(add, 7));
        steps.add(new Keep(new Row("keep", 0, false), "second"));
        for (Step step : steps) {
            System.out.println(line(step));
        }
        Machine machine = new Machine();
        machine.run(steps);
        machine.run(steps);
        System.out.println(machine.kept);
        int slowest = 0;
        for (Step step : steps) {
            slowest = Math.max(slowest, step.delay());
        }
        System.out.println("slowest " + slowest);
    }
}
