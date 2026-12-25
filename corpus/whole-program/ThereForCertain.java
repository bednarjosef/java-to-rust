import java.util.ArrayList;
import java.util.List;

/** An engine that only some machines have, and that the code for those takes as given. */
public class ThereForCertain {
    static final class Engine {
        final String name;
        final int power;
        final int[] gears;
        int heat;
        int wear;

        Engine(String name, int power, int[] gears) {
            this.name = name;
            this.power = power;
            this.gears = gears;
        }
    }

    static final class Machine {
        final int weight;
        final Engine engine;
        Integer driver;
        int distance;

        Machine(int weight, Engine engine) {
            this.weight = weight;
            this.engine = engine;
        }

        boolean drives() {
            return engine != null;
        }

        int speed(int gear) {
            return engine.power * engine.gears[gear] / weight;
        }

        void run(int gear) {
            distance += speed(gear);
            engine.heat += gear * 5;
            engine.wear += engine.heat / 10;
            if (engine.heat > 20) {
                engine.heat = 20 - driver;
            }
        }

        void rest() {
            engine.heat = Math.max(0, engine.heat - 8);
        }

        int highest() {
            return engine.gears.length - 1;
        }

        boolean worn() {
            return engine.wear > engine.power / 20;
        }

        String line() {
            return engine.name + " drove " + distance + " heat " + engine.heat + " wear " + engine.wear
                    + (worn() ? " worn" : "") + " driver " + driver;
        }
    }

    public static void main(String[] args) {
        List<Machine> machines = new ArrayList<>();
        machines.add(new Machine(10, new Engine("tractor", 90, new int[] {1, 2, 3})));
        machines.add(new Machine(3, null));
        machines.add(new Machine(4, new Engine("moped", 20, new int[] {1, 3})));
        int number = 1;
        for (Machine machine : machines) {
            if (machine.drives()) {
                machine.driver = number;
            }
            number++;
        }
        for (int step = 0; step < 6; step++) {
            for (Machine machine : machines) {
                if (!machine.drives()) {
                    machine.distance--;
                } else if (step % 3 == 2) {
                    machine.rest();
                } else {
                    machine.run(Math.min(step, machine.highest()));
                }
            }
        }
        for (Machine machine : machines) {
            System.out.println(machine.drives() ? machine.line() : "trailer " + machine.distance);
        }
    }
}
