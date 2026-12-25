import java.util.ArrayList;
import java.util.List;

/** Builders that start with what another object has, and constructors that check and work out. */
public class BuiltFromAnother {
  static final class Spell {
    final String name;
    final int radius;
    final int damage;
    final boolean air;
    final List<String> tags;
    final int speed;

    Spell(String name, int radius, int damage, boolean air, List<String> tags, int speed) {
      if (radius < 0) {
        throw new IllegalArgumentException("radius " + radius + " of " + name);
      }
      if (speed == 0) {
        speed = 100;
      }
      this.name = name;
      this.radius = radius;
      this.damage = damage;
      this.air = air;
      this.tags = tags;
      this.speed = speed;
    }

    static Builder builder() {
      return new Builder();
    }

    Builder toBuilder() {
      return new Builder().name(name).radius(radius).damage(damage).air(air).tags(tags).speed(speed);
    }

    String text() {
      return name + " " + radius + " " + damage + " " + air + " " + tags + " " + speed;
    }

    static final class Builder {
      private String name;
      private int radius;
      private int damage;
      private boolean air;
      private List<String> tags;
      private int speed;

      Builder name(String name) {
        this.name = name;
        return this;
      }

      Builder radius(int radius) {
        this.radius = radius;
        return this;
      }

      Builder damage(int damage) {
        this.damage = damage;
        return this;
      }

      Builder air(boolean air) {
        this.air = air;
        return this;
      }

      Builder tags(List<String> tags) {
        this.tags = tags;
        return this;
      }

      Builder speed(int speed) {
        this.speed = speed;
        return this;
      }

      Spell build() {
        return new Spell(name, radius, damage, air, tags, speed);
      }
    }
  }

  static Spell grown(Spell s, int by) {
    return s.toBuilder().radius(s.radius + by).build();
  }

  static Spell renamed(Spell s, String name) {
    return s.toBuilder().name(name + "/" + s.name).damage(s.damage * 2).build();
  }

  public static void main(String[] args) {
    List<Spell> all = new ArrayList<>();
    all.add(Spell.builder().name("arrows").radius(1400).damage(90).air(true).tags(List.of("a", "b")).build());
    all.add(Spell.builder().name("log").radius(1950).damage(240).tags(List.of("ground")).speed(200).build());
    List<Spell> more = new ArrayList<>();
    for (Spell s : all) {
      Spell bigger = grown(s, 100);
      more.add(bigger);
      more.add(renamed(bigger, "big"));
      more.add(renamed(s, "small"));
    }
    for (Spell s : all) {
      System.out.println(s.text());
    }
    int sum = 0;
    for (Spell s : more) {
      System.out.println(s.text());
      sum += s.damage + s.tags.size() + (s.air ? 1 : 0);
    }
    System.out.println(sum);
    try {
      grown(all.get(0), -2000);
    } catch (IllegalArgumentException e) {
      System.out.println(e.getMessage());
    }
  }
}
