import java.util.ArrayList;
import java.util.List;

/** Tests in a row that end the same way, what is left of a division, and kinds of a thing that are asked for often. */
public class GuardsAndKinds {
    static final int LONGEST = 40;

    static int turn(int time, int length) {
        return time - time / length * length;
    }

    /** How far something of the length reaches; nothing for what is no length. */
    static int reach(int length, int width, boolean open) {
        if (length < 1) {
            return 0;
        }
        if (length > LONGEST) {
            return 0;
        }
        if (!open) {
            return 0;
        }
        if (width == 3) {
            return width;
        }
        return length * width;
    }

    abstract static class Vehicle {
        final String name;
        int x;
        Vehicle ahead;

        Vehicle(String name, int x) {
            this.name = name;
            this.x = x;
        }

        abstract void step(int time);

        abstract String shown();
    }

    static final class Train extends Vehicle {
        final List<Integer> wagons = new ArrayList<>();
        int speed;
        int stops;
        int held;

        Train(String name, int x, int speed) {
            super(name, x);
            this.speed = speed;
        }

        @Override
        void step(int time) {
            held = Math.max(0, held - 1);
            if (held == 0) {
                x += speed;
            }
            if (turn(time, 4) == 3) {
                stops++;
                held = 2;
                wagons.add(time);
            }
        }

        @Override
        String shown() {
            return name + " at " + x + " with " + wagons + " after " + stops;
        }
    }

    static final class Boat extends Vehicle {
        int draft;
        int load;
        boolean docked;

        Boat(String name, int x, int draft) {
            super(name, x);
            this.draft = draft;
        }

        @Override
        void step(int time) {
            docked = turn(time, 3) == 0;
            if (docked) {
                load += draft;
                draft++;
            } else {
                x += 2;
            }
        }

        @Override
        String shown() {
            return name + " at " + x + ", " + load + (docked ? " docked" : " at sea");
        }
    }

    /** Moves the load of a boat onto a train, if both are there. */
    static int handOver(Vehicle from, Vehicle to) {
        if (!(from instanceof Boat)) {
            return 0;
        }
        if (!(to instanceof Train)) {
            return 0;
        }
        Boat boat = (Boat) from;
        Train train = (Train) to;
        int moved = Math.min(boat.load, 5);
        boat.load -= moved;
        boat.docked = false;
        boat.draft = boat.draft - moved / 2;
        train.wagons.add(moved);
        train.held = train.held + train.stops;
        train.speed = Math.max(1, train.speed - moved / 3);
        return moved;
    }

    public static void main(String[] args) {
        List<Vehicle> all = new ArrayList<>();
        all.add(new Train("Rail", 0, 5));
        all.add(new Boat("Tide", 10, 2));
        all.add(new Train("Local", 20, 2));
        all.add(new Boat("Reed", 7, 1));
        all.get(0).ahead = all.get(2);
        all.get(1).ahead = all.get(3);
        for (int time = 0; time < 12; time++) {
            for (Vehicle v : all) {
                v.step(time);
            }
            if (turn(time, 5) == 4) {
                System.out.println("moved " + handOver(all.get(1), all.get(0)) + " and " + handOver(all.get(0), all.get(3)));
            }
        }
        for (Vehicle v : all) {
            System.out.println(v.shown() + (v.ahead == null ? "" : ", behind " + v.ahead.name));
        }
        System.out.println(reach(3, 2, true) + " " + reach(41, 2, true) + " " + reach(0, 2, true) + " "
                + reach(5, 3, false) + " " + reach(5, 3, true));
        System.out.println(turn(-7, 3) + " " + turn(17, 5));
    }
}
