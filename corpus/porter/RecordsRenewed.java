import java.util.*;

public class RecordsRenewed {
    record Speed(int walk, int run) {}

    static class Route {
        final List<String> stops = new ArrayList<>();
        int at;
        void add(String s) { stops.add(s); }
        String next() { return at < stops.size() ? stops.get(at++) : "nowhere"; }
    }

    static class Timer {
        int left;
        Timer(int left) { this.left = left; }
        boolean tick() { return --left <= 0; }
    }

    record Unit(String name, Route route, Timer timer, Speed speed, int range) {
        Unit withRange(int range) { return new Unit(name, route, timer, speed, range); }
        boolean near(int d) { return d <= range; }
    }

    static class Walker {
        private Unit unit;
        private int walked;

        Walker(String name) {
            unit = new Unit(name, new Route(), new Timer(3), new Speed(1, 2), 5);
        }

        void visit(String stop) { unit.route().add(stop); }

        void swap(Speed speed) {
            unit = new Unit(unit.name(), unit.route(), unit.timer(), speed, unit.range() + 1);
        }

        void reach(int range) { unit = unit.withRange(range); }

        void step() {
            if (unit.timer().tick()) {
                unit.timer().left = 2;
                walked += unit.speed().run();
                System.out.println(unit.name() + " to " + unit.route().next());
            } else {
                walked += unit.speed().walk();
            }
        }

        Unit unit() { return unit; }
    }

    static int seen(Unit a, Unit b) {
        return (a.near(b.range()) ? 1 : 0) + (b.near(a.range()) ? 2 : 0);
    }

    public static void main(String[] args) {
        Walker ann = new Walker("Ann");
        Walker bo = new Walker("Bo");
        for (String s : "mill bridge farm".split(" ")) { ann.visit(s); bo.visit(s + "!"); }
        for (int i = 0; i < 9; i++) {
            ann.step();
            bo.step();
            if (i == 3) ann.swap(new Speed(4, 9));
            if (i == 5) bo.reach(2);
        }
        System.out.println(ann.walked + " " + bo.walked + " " + seen(ann.unit(), bo.unit()));
        System.out.println(ann.unit().range() + " " + bo.unit().range() + " " + ann.unit().speed());
    }
}
