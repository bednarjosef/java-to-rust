import java.util.ArrayList;
import java.util.List;

/// Machines with far more fields than any of them needs at first, each kind made by a constructor of
/// its own.
public class ManyFieldsMostlyBlank {
    enum Kind { PUMP, CRANE }

    static class Machine {
        final Kind kind;
        final String name;
        final int power;
        int heat;
        int turns;
        int load;
        int height;
        int angle;
        int water;
        int leaks;
        int repairs;
        int lastRepair = -1;
        int rest;
        int served;
        int broken;
        int speed = 1;
        boolean hot;
        boolean moving;
        boolean stuck;
        boolean loud;
        double wear;
        double noise;
        String note = "";
        Machine next;
        final List<String> log = new ArrayList<>();

        Machine(String name, int power, int water) {
            this.kind = Kind.PUMP;
            this.name = name;
            this.power = power;
            this.water = water;
            this.rest = water / 10;
        }

        Machine(String name, int power, int height, boolean loud) {
            this.kind = Kind.CRANE;
            this.name = name;
            this.power = power;
            this.height = height;
            this.loud = loud;
        }

        void run(int hour) {
            turns++;
            wear += power * 0.25;
            switch (kind) {
                case PUMP -> {
                    water -= power;
                    heat += water % 7;
                    if (heat > 20) {
                        hot = true;
                        broken++;
                        heat = 0;
                        note = "hot at " + hour;
                        speed++;
                    }
                    if (water < 0) {
                        leaks++;
                        water += 20;
                        log.add(name + " leaks at " + hour);
                    }
                    moving = leaks < 2;
                }
                case CRANE -> {
                    angle = (angle + power * speed * 10) % 360;
                    load += height > 10 ? 2 : 1;
                    noise += loud ? 1.5 : 0.5;
                    if (load > 5) {
                        stuck = true;
                        served += load;
                        load = 0;
                    } else {
                        stuck = false;
                    }
                }
            }
            if (wear > 5) {
                repairs++;
                lastRepair = hour;
                wear = 0;
                rest += 2;
                if (next != null) {
                    next.log.add(name + " rests");
                }
            }
        }

        String told() {
            return name + " " + turns + " " + heat + " " + hot + " " + load + " " + angle + " " + water + " " + leaks + " "
                    + repairs + " " + lastRepair + " " + rest + " " + served + " " + broken + " " + speed + " "
                    + moving + " " + stuck + " " + wear + " " + noise + " [" + note + "] " + log;
        }
    }

    public static void main(String[] args) {
        List<Machine> all = new ArrayList<>();
        all.add(new Machine("well", 3, 12));
        all.add(new Machine("tower", 4, 25, true));
        all.add(new Machine("arm", 2, 5, false));
        all.add(new Machine("spring", 5, 40));
        for (int i = 0; i + 1 < all.size(); i++) {
            all.get(i).next = all.get(i + 1);
        }
        for (int hour = 0; hour < 12; hour++) {
            for (Machine machine : all) {
                machine.run(hour);
            }
        }
        for (Machine machine : all) {
            System.out.println(machine.told());
        }
    }
}
