import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.TreeMap;
import java.util.TreeSet;

/** Records with maps in them, read from rows by builders that are filled step by step. */
public class RecordsFromRows {
  record Columns(
      String name, int speed, boolean homing, List<String> tags, Integer radius, Map<String, Integer> extra) {
    Columns {
      if (speed < 0) {
        throw new IllegalArgumentException("speed " + speed);
      }
    }

    static Builder builder() {
      return new Builder();
    }

    Builder toBuilder() {
      return new Builder().name(name).speed(speed).homing(homing).tags(tags).radius(radius).extra(extra);
    }

    static Map<String, Integer> none() {
      return Map.of();
    }

    static class Builder {
      private String name;
      private int speed;
      private boolean homing;
      private List<String> tags;
      private Integer radius;
      private Map<String, Integer> extra;
      private boolean extraSet;

      Builder name(String name) {
        this.name = name;
        return this;
      }

      Builder speed(int speed) {
        this.speed = speed;
        return this;
      }

      Builder homing(boolean homing) {
        this.homing = homing;
        return this;
      }

      Builder tags(List<String> tags) {
        this.tags = tags;
        return this;
      }

      Builder radius(Integer radius) {
        this.radius = radius;
        return this;
      }

      Builder extra(Map<String, Integer> extra) {
        this.extra = extra;
        this.extraSet = true;
        return this;
      }

      Columns build() {
        Map<String, Integer> value = this.extra;
        if (!this.extraSet) {
          value = none();
        }
        return new Columns(name, speed, homing, tags, radius, value);
      }
    }
  }

  static final class Row {
    final Map<String, String> cells;

    Row(Map<String, String> cells) {
      this.cells = cells;
    }

    int number(String column) {
      return Integer.parseInt(cells.getOrDefault(column, "0"));
    }

    String text(String column) {
      return cells.get(column);
    }
  }

  /** What is known of a row, and the lengths of the other cells. */
  static Map<String, Integer> unread(Map<String, Integer> known, Row row, Set<String> skip) {
    Map<String, Integer> out = new TreeMap<>(known);
    for (String column : new TreeSet<>(row.cells.keySet())) {
      if (!skip.contains(column)) {
        out.put(column, row.cells.get(column).length());
      }
    }
    return out;
  }

  static Columns read(Row row) {
    Columns.Builder b = Columns.builder().name(row.text("Name")).speed(row.number("Speed"));
    if (row.text("Homing") != null) {
      b.homing(row.text("Homing").equals("TRUE"));
    }
    b.tags(List.of(row.cells.getOrDefault("Tags", "none").split("\\+")));
    Columns data = b.build();
    if (row.text("Radius") != null) {
      data = data.toBuilder().radius(row.number("Radius")).build();
    }
    Map<String, Integer> known = data.extra();
    if (data.homing()) {
      return data;
    }
    return data.toBuilder().extra(unread(known, row, Set.of("Name", "Speed", "Tags"))).build();
  }

  static Columns bare(Columns row) {
    return row.toBuilder().name("").tags(null).build();
  }

  public static void main(String[] args) {
    List<Row> rows =
        List.of(
            new Row(Map.of("Name", "Arrow", "Speed", "600", "Homing", "TRUE")),
            new Row(Map.of("Name", "Rock", "Speed", "90", "Radius", "1500", "Tags", "a+b")),
            new Row(Map.of("Name", "Bolt", "Speed", "90", "Radius", "1500", "Tags", "c", "Odd", "x")));
    List<Columns> all = new ArrayList<>();
    for (Row row : rows) {
      all.add(read(row));
    }
    for (Columns c : all) {
      System.out.println(c.name() + " " + c.speed() + " " + c.homing() + " " + c.tags());
      System.out.println("  " + c.radius() + " " + c.extra());
      int same = 0;
      for (Columns d : all) {
        if (bare(c).equals(bare(d))) {
          same++;
        }
      }
      System.out.println("  " + same);
    }
    try {
      all.get(0).toBuilder().speed(-1).build();
    } catch (IllegalArgumentException e) {
      System.out.println(e.getMessage());
    }
  }
}
