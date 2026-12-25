import java.util.ArrayList;
import java.util.List;

/** Parts of an object that a method asks again and again, and that only some objects have. */
public class PartsNamed {
  record Zone(String name, boolean shaped, int radius, int width, String buff) {}

  static class Entity {
    final int id;
    final int x;
    final int y;
    final Zone zone;
    final List<Entity> seen = new ArrayList<>();
    int hits;
    Entity target;

    Entity(int id, int x, int y, Zone zone) {
      this.id = id;
      this.x = x;
      this.y = y;
      this.zone = zone;
    }

    void hit(World world) {
      if (zone.shaped() && zone.radius() >= 1) {
        world.log(this, zone.radius());
      } else if (zone.shaped()) {
        world.log(this, zone.width() / 2);
      } else {
        world.log(this, 0);
      }
      if (zone.buff() != null) {
        world.buff(this, zone.buff());
        hits += zone.radius();
      }
      if (target != null && target.zone != null) {
        target.hits += target.zone.width() + zone.radius();
        target.seen.add(this);
      }
    }

    /** Asks for what may be missing only where it is there. */
    String told() {
      if (target != null) {
        return target.id + (target.zone == null ? "" : " " + target.zone.name() + target.zone.width());
      }
      return hits > 3 && zone.width() > 10 ? "wide " + zone.width() : "none";
    }
  }

  static class World {
    final List<Entity> entities = new ArrayList<>();
    final List<String> lines = new ArrayList<>();

    void log(Entity e, int radius) {
      e.hits++;
      lines.add(e.id + " at " + e.x + "," + e.y + " with " + radius);
    }

    void buff(Entity from, String name) {
      for (Entity e : entities) {
        if (e != from && e.x == from.x) {
          e.hits += name.length();
          e.target = from;
        }
      }
    }
  }

  public static void main(String[] args) {
    World world = new World();
    for (int i = 0; i < 6; i++) {
      String buff = i % 3 == 0 ? null : "buff" + i;
      Zone zone = i == 5 ? null : new Zone("z" + i, i % 2 == 0, i % 3, i * 10, buff);
      world.entities.add(new Entity(i, i % 2, i, zone));
    }
    for (Entity e : world.entities) {
      if (e.zone != null) {
        e.hit(world);
      }
    }
    for (Entity e : world.entities) {
      System.out.println(e.id + ": " + e.hits + ", " + e.told() + ", " + e.seen.size());
    }
    for (String line : world.lines) {
      System.out.println(line);
    }
  }
}
