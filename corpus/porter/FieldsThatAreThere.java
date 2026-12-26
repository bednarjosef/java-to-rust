import java.util.ArrayList;
import java.util.List;

/** Fields that can be missing, but that most who ask for them know to be there. */
public class FieldsThatAreThere {
  static final class Health {
    int points;
    final int most;

    Health(int points) {
      this.points = points;
      this.most = points;
    }
  }

  static final class Data {
    final String name;
    final int speed;
    final int reach;

    Data(String name, int speed, int reach) {
      this.name = name;
      this.speed = speed;
      this.reach = reach;
    }
  }

  static class Unit {
    private final Health health;
    private final Data data;
    private int at;

    Unit(Health health, Data data, int at) {
      this.health = health;
      this.data = data;
      this.at = at;
    }

    Health health() {
      return health;
    }

    Data data() {
      return data;
    }

    boolean alive() {
      return health != null && health.points > 0;
    }

    boolean known() {
      return data != null;
    }

    void move(int time) {
      at += data.speed * time;
    }

    void heal() {
      health.points = Math.min(health.most, health.points + 1);
    }

    int left() {
      return health.points * 100 / health.most;
    }

    int reaches(int far) {
      int most = at + data.reach;
      return Math.min(most, far);
    }

    boolean slower(Unit other) {
      return data.speed < other.data.speed;
    }

    void rest(int time) {
      for (int i = 0; i < time; i++) {
        at -= data.speed > at ? 0 : data.speed;
      }
    }

    void follow(Unit other) {
      int step = Math.min(data.speed, Math.abs(other.at - at));
      at += other.at > at ? step : -step;
    }

    void tell(List<String> log) {
      log.add(data.name + " can go " + data.speed + " and reach " + data.reach);
    }

    boolean named(String name) {
      return data.name.equals(name);
    }

    String told() {
      return data.name + " at " + at + (health == null ? "" : ", " + left() + "%");
    }
  }

  static boolean near(Unit one, Unit other) {
    return Math.abs(one.at - other.at) <= one.data().reach + other.data().reach;
  }

  static void hit(Unit from, Unit to, int by) {
    if (near(from, to) && to.alive()) {
      to.health().points -= by + from.data().speed;
      System.out.println(from.data().name + " hits " + to.data().name + ", " + to.health().points);
    }
  }

  static Unit fastest(List<Unit> units) {
    Unit best = null;
    for (Unit unit : units) {
      if (unit.known() && (best == null || unit.data().speed > best.data().speed)) {
        best = unit;
      }
    }
    return best;
  }

  static int sum(List<Unit> units) {
    int sum = 0;
    for (Unit unit : units) {
      if (unit.alive()) {
        sum += unit.health().points * 10 / unit.health().most;
      }
    }
    return sum;
  }

  public static void main(String[] args) {
    List<Unit> units = new ArrayList<>();
    units.add(new Unit(new Health(30), new Data("knight", 2, 1), 0));
    units.add(new Unit(new Health(12), new Data("archer", 3, 5), 14));
    units.add(new Unit(null, new Data("wall", 0, 1), 6));
    units.add(new Unit(new Health(3), null, 2));
    for (int time = 1; time <= 4; time++) {
      for (Unit unit : units) {
        if (unit.known()) {
          unit.move(time % 2 == 0 ? -1 : 1);
        }
      }
      hit(units.get(1), units.get(0), time);
      hit(units.get(0), units.get(1), time * 2);
      hit(units.get(0), units.get(2), 1);
      units.get(0).heal();
      System.out.println(sum(units));
    }
    for (Unit unit : units) {
      System.out.println(unit.known() ? unit.told() : "nobody, " + unit.left() + "%");
    }
    List<String> log = new ArrayList<>();
    for (Unit unit : units) {
      if (!unit.known()) {
        continue;
      }
      if (unit.slower(units.get(1))) {
        unit.follow(units.get(1));
      } else {
        unit.rest(2);
      }
      unit.tell(log);
      log.add(unit.reaches(9) + (unit.named("wall") ? " stays" : " goes"));
    }
    log.forEach(System.out::println);
    System.out.println(fastest(units).data().name);
  }
}
