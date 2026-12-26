import java.util.ArrayList;
import java.util.List;

/// Parts of a machine with hooks that most of them leave empty, and values that few of them read.
public class QuietHooks {
    record Reading(int at, int level) {}

    static abstract class Part {
        final String name;
        int worn;

        Part(String name, String maker, int weight) {
            this.name = name;
            if (weight < 0) {
                throw new IllegalArgumentException(name);
            }
        }

        void started(Machine machine, int at) {}

        void heard(Reading reading) {}

        void stopped(Machine machine, String why) {}

        abstract int step(Machine machine, int at, int load);
    }

    static class Wheel extends Part {
        Wheel(String name) {
            super(name, "Rad", 3);
        }

        @Override
        int step(Machine machine, int at, int load) {
            worn += load;
            return at * 2;
        }
    }

    static class Belt extends Part {
        private int stretched;

        Belt(String name) {
            super(name, "Riemen", 1);
        }

        @Override
        void started(Machine machine, int at) {
            stretched = at + 1;
        }

        @Override
        int step(Machine machine, int at, int load) {
            stretched++;
            return stretched + load;
        }
    }

    static class Lamp extends Part {
        Lamp(String name) {
            super(name, "Licht", 0);
        }

        @Override
        int step(Machine machine, int at, int load) {
            return machine.turns % 2;
        }
    }

    static class Machine {
        final List<Part> parts = new ArrayList<>();
        int turns;
        int sum;

        int level(int at) {
            return parts.get(at).worn + turns;
        }

        boolean turned(int at) {
            turns++;
            return at > 1;
        }

        void run(int rounds) {
            for (int i = 0; i < parts.size(); i++) {
                parts.get(i).started(this, i);
            }
            for (int round = 0; round < rounds; round++) {
                for (int i = 0; i < parts.size(); i++) {
                    Part part = parts.get(i);
                    sum += part.step(this, i, round);
                    part.heard(new Reading(i, level(i)));
                    boolean late = turned(i);
                }
            }
            for (Part part : parts) {
                part.stopped(this, "after " + rounds);
            }
        }
    }

    public static void main(String[] args) {
        Machine machine = new Machine();
        machine.parts.add(new Wheel("front"));
        machine.parts.add(new Belt("long"));
        machine.parts.add(new Lamp("red"));
        machine.parts.add(new Wheel("back"));
        machine.run(4);
        System.out.println(machine.sum + " after " + machine.turns);
        for (Part part : machine.parts) {
            System.out.println(part.name + " " + part.worn);
        }
    }
}
