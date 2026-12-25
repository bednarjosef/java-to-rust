import java.util.*;

/** Listeners made inside of the objects that they listen to. */
public class ListenersOfUnits {
    static final class Unit {
        final List<String> log = new ArrayList<>();
        final ListenersOfUnits world;
        int hp = 10;
        Listener l;
        Unit(ListenersOfUnits w) { world = w; }
        final class Active implements Listener {
            public void started(String action, int phase) {
                if (action.length() > 3) {
                    world.events.add(action + log.size());
                } else if (phase > 2) {
                    world.events.add("p" + phase + log.size());

                }
            }
        }
    }
    interface Listener { void started(String action, int phase); }
    static final class Quiet implements Listener { public void started(String action, int phase) {} }
    final List<String> events = new ArrayList<>();
    final List<Unit> units = new ArrayList<>();
    public static void main(String[] args) {
        ListenersOfUnits w = new ListenersOfUnits();
        for (int i = 0; i < 3; i++) {
            Unit u = new Unit(w);
            u.l = i == 1 ? new Quiet() : u.new Active();
            w.units.add(u);
        }
        for (int i = 0; i < 4; i++) for (Unit u : w.units) { u.l.started("a".repeat(i + 1), i); u.log.add("x"); }
        System.out.println(w.events);
    }
}
