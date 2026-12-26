import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

/** Objects that never change: each change makes a new one with everything else the same. */
public class WithOneThingChanged {
    static final class Ship {
        private final String name;
        private final int speed;
        private final int crew;
        private final boolean armed;
        private final List<String> cargo;

        Ship(String name, int speed, int crew, boolean armed, List<String> cargo) {
            this.name = name;
            this.speed = speed;
            this.crew = crew;
            this.armed = armed;
            this.cargo = cargo;
        }

        Ship withSpeed(int faster) {
            return new Ship(name, faster, crew, armed, cargo);
        }

        Ship withCrew(int more) {
            return new Ship(name, speed, crew + more, armed, cargo);
        }

        Ship loaded(String what) {
            List<String> all = new ArrayList<>(cargo);
            all.add(what);
            return new Ship(name, speed, crew, armed, all);
        }

        boolean isReady(Map<String, Integer> needs) {
            if (crew >= 10) {
                return true;
            }
            return needs.containsKey(name) && crew >= needs.get(name);
        }

        boolean isFast() {
            if (cargo.size() > 2) {
                return false;
            }
            return speed > 20 || armed && speed > 15;
        }

        String line() {
            return name + " " + speed + " kn, crew " + crew + (armed ? ", armed " : " ") + cargo;
        }
    }

    record Route(String from, String to, int length, int days) {
        Route reversed() {
            return new Route(to, from, length, days);
        }

        Route slower() {
            return new Route(from, to, length, days + 1);
        }
    }

    public static void main(String[] args) {
        Map<String, Integer> needs = new HashMap<>();
        needs.put("Anna", 4);
        needs.put("Berta", 8);
        Ship anna = new Ship("Anna", 18, 3, true, List.of());
        Ship berta = new Ship("Berta", 14, 6, false, List.of("coal"));
        List<Ship> fleet = List.of(
            anna,
            anna.withCrew(1),
            anna.withSpeed(12).loaded("tea"),
            berta.withCrew(5).loaded("iron").loaded("salt").withSpeed(30),
            berta.loaded("rice").withCrew(1));
        for (Ship ship : fleet) {
            System.out.println(ship.line() + " ready=" + ship.isReady(needs) + " fast=" + ship.isFast());
        }
        Route route = new Route("Bremen", "Oslo", 520, 3);
        System.out.println(route.slower());
        System.out.println(route.reversed().slower());
        System.out.println(route);
    }
}
