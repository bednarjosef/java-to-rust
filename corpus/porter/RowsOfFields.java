import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;

/**
 * A table of ferries in text. Each field of a row can be wrong in one of several ways. A row of the
 * program's own is right, or the program ends; one that a harbour sends in can be refused.
 */
public class RowsOfFields {
  static class FieldException extends RuntimeException {
    final String field;

    FieldException(String field, String message) {
      super(message);
      this.field = field;
    }
  }

  static class MissingField extends FieldException {
    MissingField(String field) {
      super(field, "there is no " + field);
    }
  }

  static class BadField extends FieldException {
    final String text;

    BadField(String field, String text) {
      super(field, field + " cannot be '" + text + "'");
      this.text = text;
    }
  }

  static class Row {
    final Map<String, String> fields = new LinkedHashMap<>();

    Row(String line) {
      for (String part : line.split(";")) {
        int at = part.indexOf('=');
        fields.put(part.substring(0, at).trim(), part.substring(at + 1).trim());
      }
    }

    String text(String field) {
      String value = fields.get(field);
      if (value == null) {
        throw new MissingField(field);
      }
      return value;
    }

    int number(String field) {
      String value = text(field);
      int sum = 0;
      for (char c : value.toCharArray()) {
        if (c < '0' || c > '9') {
          throw new BadField(field, value);
        }
        sum = sum * 10 + (c - '0');
      }
      return sum;
    }

    boolean yes(String field) {
      String value = text(field);
      if (!value.equals("yes") && !value.equals("no")) {
        throw new BadField(field, value);
      }
      return value.equals("yes");
    }
  }

  record Ferry(String name, String from, String to, int minutes, int cars, boolean winter) {}

  /** Nothing catches what is wrong in one of these. */
  static class Timetable {
    final List<Ferry> ferries = new ArrayList<>();
    int longest;

    Ferry ferry(String line) {
      Row row = new Row(line);
      String name = row.text("name");
      String from = row.text("from");
      String to = row.text("to");
      if (from.equals(to)) {
        throw new BadField("to", to);
      }
      int minutes = row.number("minutes");
      int cars = row.number("cars");
      boolean winter = row.yes("winter");
      return new Ferry(name, from, to, minutes, cars, winter);
    }

    void add(String line) {
      Ferry ferry = ferry(line);
      ferries.add(ferry);
      longest = Math.max(longest, ferry.minutes());
    }
  }

  /** What a harbour asks for: how many cars, and whether in winter. */
  static String answer(Timetable table, String request) {
    int cars;
    boolean winter;
    try {
      Row row = new Row(request);
      cars = row.number("cars");
      winter = row.yes("winter");
    } catch (MissingField e) {
      return "say " + e.field + ", please";
    } catch (BadField e) {
      return "refused: " + e.getMessage() + " (" + e.text.length() + " characters)";
    }
    StringBuilder found = new StringBuilder();
    for (Ferry f : table.ferries) {
      if (f.cars() >= cars && (f.winter() || !winter)) {
        found.append(found.length() == 0 ? "" : ", ").append(f.name());
      }
    }
    return found.length() == 0 ? "nothing" : found.toString();
  }

  static Ferry find(Timetable table, String name) {
    for (Ferry f : table.ferries) {
      if (f.name().equals(name)) {
        return f;
      }
    }
    return null;
  }

  /** The minutes of a journey with several ferries, which all have to be there. */
  static int journey(Timetable table, String... names) {
    int sum = 0;
    try {
      for (String name : names) {
        Ferry ferry = find(table, name);
        sum += ferry.minutes();
        if (sum > 180) {
          throw new IllegalStateException("too long after " + ferry.name());
        }
      }
      return sum;
    } finally {
      System.out.println("asked for " + names.length + ", sum " + sum);
    }
  }

  public static void main(String[] args) {
    Timetable table = new Timetable();
    String[] lines = {
      "name=Tern; from=Ost; to=Skar; minutes=45; cars=20; winter=yes",
      "name=Gull; from=Skar; to=Vik; minutes=110; cars=64; winter=no",
      "name=Auk; from=Vik; to=Ost; minutes=75; cars=8; winter=yes",
    };
    for (String line : lines) {
      table.add(line);
    }
    System.out.println(table.ferries.size() + " ferries, the longest " + table.longest + " minutes");
    String[] requests = {
      "cars=10; winter=no", "cars=10; winter=yes", "cars=65; winter=no", "cars=many; winter=no",
      "winter=yes", "cars=1; winter=perhaps", "cars=1",
    };
    for (String request : requests) {
      System.out.println(request + ": " + answer(table, request));
    }
    System.out.println(journey(table, "Tern", "Gull"));
    try {
      System.out.println(journey(table, "Tern", "Auk", "Gull", "Auk"));
    } catch (IllegalStateException e) {
      System.out.println("no: " + e.getMessage());
    }
  }
}
