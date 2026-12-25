import java.util.ArrayList;
import java.util.List;

/** Parameters and variables that take a cleaned or copied form of their own value. */
public class RefinedInPlace {
  record Data(String name, List<String> columns, int size) {
    Data {
      columns = columns == null ? List.of() : List.copyOf(columns);
      size = Math.max(size, 1);
    }

    Data named(String other) {
      return new Data(other, columns, size);
    }
  }

  static String clean(String text) {
    text = text.trim();
    if (text.isEmpty()) {
      return "nothing";
    }
    text = text.toLowerCase();
    text = text.replace('-', '_');
    return text + text.length();
  }

  static Data read(String[] cells, List<Data> all) {
    List<String> left = new ArrayList<>();
    String name = cells[0];
    name = name + "!";
    for (int i = 1; i < cells.length; i++) {
      if (cells[i].startsWith("?")) {
        left.add(cells[i]);
      }
    }
    Data data = new Data(name, left, cells.length - 3);
    left.add("late");
    all.add(new Data(name + left.size(), left, 2));
    return data;
  }

  /** The variable is one thing before the first loop, another before the second. */
  static int twice(int[] numbers, int limit) {
    int at = 0;
    int sum = 0;
    while (at < numbers.length && numbers[at] < limit) {
      sum += numbers[at];
      at++;
    }
    limit = limit * 2 + at;
    at = numbers.length - 1;
    while (at >= 0 && numbers[at] > limit) {
      sum -= numbers[at];
      at--;
    }
    limit = sum;
    for (int i = 0; i < 2; i++) {
      int part = limit / (i + 1);
      part = part % 7;
      sum += part;
    }
    return sum;
  }

  public static void main(String[] args) {
    System.out.println(clean("  Ab-C ") + clean("   "));
    List<Data> all = new ArrayList<>();
    Data data = read(new String[] {"one", "?a", "b", "?c", "d"}, all);
    all.add(data);
    all.add(data.named("two"));
    all.add(new Data("none", null, 0));
    for (Data x : all) {
      System.out.println(x.name() + " " + x.columns() + " " + x.size());
    }
    System.out.println(data.equals(all.get(1)) + " " + all.get(0).equals(data));
    System.out.println(twice(new int[] {1, 2, 3, 9, 14, 20, 30}, 5));
  }
}
