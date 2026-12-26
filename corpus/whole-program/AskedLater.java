import java.util.ArrayList;
import java.util.List;
import java.util.function.IntSupplier;

/** Parts that ask their object for what it gets only after them, by functions that they run later. */
public class AskedLater {
    static class Meter {
        private final String name;
        private final IntSupplier level;
        private int highest;

        Meter(String name, IntSupplier level) {
            this.name = name;
            this.level = level;
        }

        String read() {
            int now = level.getAsInt();
            highest = Math.max(highest, now);
            return name + " " + now + " of " + highest;
        }
    }

    static class Pump {
        final int strength;
        final String maker;

        Pump(int strength, String maker) {
            this.strength = strength;
            this.maker = maker;
        }
    }

    static class Tank {
        private final List<Meter> meters = new ArrayList<>();
        private final Meter water;
        private final Meter flow;
        private final Pump pump;
        private final List<Integer> filled;
        private final int size;
        private int liters;

        Tank(int size, Pump pump) {
            water = new Meter("water", () -> liters);
            flow = new Meter("flow", this::inflow);
            meters.add(water);
            meters.add(flow);
            this.size = size;
            this.pump = pump;
            this.filled = new ArrayList<>();
            this.liters = size / 4;
        }

        private int inflow() {
            return pump.strength * filled.size();
        }

        void fill() {
            int more = Math.min(pump.strength, size - liters);
            liters += more;
            filled.add(more);
        }

        void leak(int lost) {
            liters -= lost;
        }

        void print() {
            for (Meter meter : meters) {
                System.out.println(meter.read());
            }
            System.out.println(pump.maker + ": " + filled);
        }
    }

    public static void main(String[] args) {
        Tank tank = new Tank(100, new Pump(30, "Wells"));
        tank.print();
        tank.fill();
        tank.fill();
        tank.fill();
        tank.print();
        tank.leak(45);
        tank.print();
        Tank small = new Tank(8, new Pump(5, "Hill"));
        small.fill();
        small.print();
    }
}
