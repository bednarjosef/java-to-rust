import java.util.ArrayList;
import java.util.List;

/** Methods that do several things in a row to one of the units, which know each other. */
public class SameUnitAgain {
  static final class Unit {
    final String name;
    int health = 100;
    int speed;
    int hits;
    Unit target;
    final List<Integer> route = new ArrayList<>();

    Unit(String name, int speed) {
      this.name = name;
      this.speed = speed;
    }
  }

  static final class Battle {
    final List<Unit> units = new ArrayList<>();
    int time;
    int events;

    Unit add(String name, int speed) {
      Unit unit = new Unit(name, speed);
      units.add(unit);
      return unit;
    }

    void tell(String what) {
      events++;
      System.out.println(time + " " + what);
    }

    void stop(Unit unit) {
      unit.speed = 0;
      unit.route.clear();
      unit.hits += time;
      if (unit.target != null) {
        tell(unit.name + " stops");
        unit.target = null;
      }
    }

    void strike(Unit from) {
      Unit target = from.target;
      if (target == null) {
        return;
      }
      target.health -= from.speed * 3;
      target.hits++;
      target.route.add(from.speed);
      from.hits++;
      from.route.add(-target.health);
      from.speed += target.hits;
      if (target.health < 40) {
        tell(target.name + " is weak: " + target.health + " after " + target.hits);
        stop(target);
      }
      // The same unit can be its own target.
      if (from.target == from) {
        from.health += 5;
        from.speed--;
      }
    }

    void step() {
      time++;
      for (Unit unit : units) {
        strike(unit);
        if (unit.health <= 0) {
          stop(unit);
          unit.health = 0;
        }
      }
    }
  }

  public static void main(String[] args) {
    Battle battle = new Battle();
    Unit knight = battle.add("knight", 7);
    Unit archer = battle.add("archer", 4);
    Unit healer = battle.add("healer", 2);
    knight.target = archer;
    archer.target = knight;
    healer.target = healer;
    for (int i = 0; i < 6; i++) {
      battle.step();
    }
    for (Unit unit : battle.units) {
      System.out.println(
          unit.name + " " + unit.health + " " + unit.speed + " " + unit.hits + " " + unit.route
              + (unit.target == null ? "" : " -> " + unit.target.name));
    }
    System.out.println(battle.events + " events");
  }
}
