import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import java.util.TreeMap;

/** A constructor that asks whether its arguments are there, where each caller has them. */
public class AskedAnyway {
  record Unit(
      String name,
      int speed,
      int range,
      List<String> tags,
      List<Integer> counts,
      Map<String, Integer> extra,
      String note,
      int first,
      int second) {
    Unit {
      tags = tags != null ? List.copyOf(tags) : List.of();
      counts = counts == null ? List.of() : counts;
      extra = extra != null ? extra : Map.of();
      if (note != null && note.isEmpty()) {
        note = null;
      }
    }

    static Builder builder() {
      return new Builder();
    }

    static class Builder {
      private String name;
      private int speed;
      private int range;
      private List<String> tags;
      private List<Integer> counts;
      private Map<String, Integer> extra;
      private String note;
      private int first;
      private int second;

      Builder name(String name) {
        this.name = name;
        return this;
      }

      Builder speed(int speed) {
        this.speed = speed;
        return this;
      }

      Builder range(int range) {
        this.range = range;
        return this;
      }

      Builder tags(List<String> tags) {
        this.tags = tags;
        return this;
      }

      Builder counts(List<Integer> counts) {
        this.counts = counts;
        return this;
      }

      Builder extra(Map<String, Integer> extra) {
        this.extra = extra;
        return this;
      }

      Builder first(int first) {
        this.first = first;
        return this;
      }

      Builder second(int second) {
        this.second = second;
        return this;
      }

      Unit build() {
        return new Unit(name, speed, range, tags, counts, extra, note, first, second);
      }
    }
  }

  static Unit read(String line) {
    String[] cells = line.split(",");
    List<Integer> counts = new ArrayList<>();
    for (int i = 3; i < cells.length; i++) {
      counts.add(Integer.parseInt(cells[i]));
    }
    Map<String, Integer> extra = new TreeMap<>();
    if (counts.size() > 2) {
      extra.put("many", counts.size());
    }
    return Unit.builder()
        .name(cells[0])
        .speed(Integer.parseInt(cells[1]))
        .range(Integer.parseInt(cells[2]))
        .tags(List.of(cells[0].split(" ")))
        .counts(counts)
        .extra(extra)
        .first(1)
        .second(counts.size() * 2)
        .build();
  }

  public static void main(String[] args) {
    for (String line : List.of("big rock,3,4,1,2", "arrow,9,20,1,2,3,4", "bolt,1,1")) {
      Unit u = read(line);
      System.out.println(u.name() + " " + u.speed() + " " + u.range() + " " + u.tags());
      System.out.println(u.counts() + " " + u.extra() + " " + u.note() + " " + (u.first() + u.second()));
    }
  }
}
