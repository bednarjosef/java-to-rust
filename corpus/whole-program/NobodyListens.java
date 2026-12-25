import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

/** Events that can have listeners, in a program that has none. */
public class NobodyListens {
  interface Listener {
    void hit(Unit from, Unit to, int damage);

    default void moved(Unit unit, int by) {}
  }

  static class Events {
    final List<Listener> listeners = new ArrayList<>();
    final Map<String, Listener> named = new HashMap<>();

    void add(Listener listener) {
      if (listener != null) {
        listeners.add(listener);
      }
    }

    void hit(Unit from, Unit to, int damage) {
      for (Listener listener : listeners) {
        listener.hit(from, to, damage);
      }
    }

    void moved(Unit unit, int by) {
      for (Listener listener : listeners) {
        listener.moved(unit, by);
      }
      for (Map.Entry<String, Listener> entry : named.entrySet()) {
        entry.getValue().moved(unit, by);
      }
    }

    boolean any() {
      return !listeners.isEmpty();
    }
  }

  static class Unit {
    final String name;
    int x;
    int hits = 100;

    Unit(String name, int x) {
      this.name = name;
      this.x = x;
    }
  }

  static class Game {
    final List<Unit> units = new ArrayList<>();
    final Events events = new Events();
    Listener main;

    void step() {
      for (Unit unit : units) {
        unit.x += 2;
        events.moved(unit, 2);
        if (main != null) {
          main.moved(unit, 2);
        }
      }
      for (Unit unit : units) {
        for (Unit other : units) {
          if (unit != other && Math.abs(unit.x - other.x) < 6) {
            other.hits -= 5;
            if (events.any()) {
              events.hit(unit, other, 5);
            }
            events.hit(other, unit, 0);
          }
        }
      }
    }
  }

  public static void main(String[] args) {
    Game game = new Game();
    for (int i = 0; i < 4; i++) {
      game.units.add(new Unit("u" + i, i * i));
    }
    for (int i = 0; i < 3; i++) {
      game.step();
    }
    for (Unit unit : game.units) {
      System.out.println(unit.name + " " + unit.x + " " + unit.hits);
    }
    System.out.println(game.events.listeners.size());
  }
}
