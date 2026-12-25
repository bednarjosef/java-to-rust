import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;

/** Objects made of a row's name and of columns whose reading the row and its table keep count of. */
public class MadeOfRows {
  static final class Table {
    final String name;
    final List<Row> rows = new ArrayList<>();
    final List<Row> read = new ArrayList<>();
    int reads;

    Table(String name) {
      this.name = name;
    }

    Row row(String name) {
      for (Row row : rows) {
        if (row.name.equals(name)) {
          return row;
        }
      }
      throw new IllegalArgumentException("no row " + name);
    }
  }

  static final class Row {
    final Table table;
    final String name;
    final Map<String, String> columns = new LinkedHashMap<>();
    int asked;

    Row(Table table, String name) {
      this.table = table;
      this.name = name;
    }

    String text(String column) {
      asked++;
      table.reads++;
      if (!table.read.contains(this)) {
        table.read.add(this);
      }
      return columns.getOrDefault(column, "");
    }

    int number(String column) {
      String text = text(column);
      return text.isEmpty() ? 0 : Integer.parseInt(text);
    }
  }

  static final class Card {
    final String name;
    final String unit;
    final int count;
    final int delay;
    final int radius;
    final List<Integer> steps = new ArrayList<>();

    Card(String name, String unit, int count, int delay, int radius) {
      this.name = name;
      this.unit = unit;
      this.count = Math.max(count, 1);
      this.delay = delay;
      this.radius = radius;
      for (int i = 0; i < this.count; i++) {
        steps.add(i * delay);
      }
    }

    String shown() {
      return name + " " + unit + " x" + count + " r" + radius + " " + steps;
    }
  }

  static Card card(Table table, String name) {
    Row row = table.row(name);
    return new Card(
        row.name, row.text("unit"), row.number("count"), row.number("delay"), row.number("radius"));
  }

  static void add(Table table, String name, String... cells) {
    Row row = new Row(table, name + "/" + cells.length);
    for (int i = 0; i < cells.length; i += 2) {
      row.columns.put(cells[i], cells[i + 1]);
    }
    table.rows.add(row);
  }

  public static void main(String[] args) {
    Table table = new Table("cards");
    add(table, "knights", "unit", "knight", "count", "3", "delay", "2");
    add(table, "archers", "unit", "archer", "count", "2", "radius", "7");
    add(table, "giant", "unit", "giant");
    List<Card> cards = new ArrayList<>();
    for (String name : List.of("archers/6", "knights/6", "archers/6")) {
      cards.add(card(table, name));
    }
    for (Card card : cards) {
      System.out.println(card.shown());
    }
    for (Row row : table.rows) {
      System.out.println(row.name + " " + row.asked);
    }
    System.out.println(table.name + " " + table.reads + " " + table.read.size());
  }
}
