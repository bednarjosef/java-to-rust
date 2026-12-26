import java.util.ArrayList;
import java.util.List;

/** Things that lead to one another, each with a name that is used once, or once more. */
public class UnitsAndViews {
  static final class View {
    private int x;
    private int state;
    private Unit follows;

    View(int x) {
      this.x = x;
    }
  }

  static final class Unit {
    private final String name;
    private final View view;
    private int hits;

    Unit(String name, View view) {
      this.name = name;
      this.view = view;
    }

    int reach() {
      return hits + name.length();
    }
  }

  static final class Field {
    private final List<Unit> units = new ArrayList<>();
    private int turn;

    Unit after(Unit unit) {
      int at = units.indexOf(unit);
      Unit next = units.get((at + 1) % units.size());
      return next;
    }

    int reachOf(Unit unit) {
      View view = unit.view;
      Unit follows = view.follows;
      return follows.reach() + turn;
    }

    void step() {
      int index = turn % units.size();
      Unit unit = units.get(index);
      View view = unit.view;
      view.x += reachOf(unit);
      if (view.x > 20) {
        Unit other = view.follows;
        View far = other.view;
        far.state++;
        view.follows = after(other);
        view.x -= 20;
      }
      Unit last = view.follows;
      index = (index + 1) % units.size();
      units.get(index).hits += last.view.state;
      turn++;
    }
  }

  public static void main(String[] args) {
    Field field = new Field();
    for (String name : new String[] {"ant", "beetle", "cicada", "dor"}) {
      field.units.add(new Unit(name, new View(name.length())));
    }
    for (Unit unit : field.units) {
      unit.view.follows = field.after(unit);
    }
    for (int i = 0; i < 14; i++) {
      field.step();
    }
    for (Unit unit : field.units) {
      View view = unit.view;
      System.out.println(
          unit.name + " " + view.x + " " + view.state + " " + unit.hits + " " + view.follows.name);
    }
  }
}
