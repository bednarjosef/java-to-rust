import java.util.ArrayList;
import java.util.List;
import java.util.Objects;

/** Records that copy the list they are given, which goes on growing where it was made. */
public class NotesCopied {
  record Row(String name, int size, List<String> notes) {
    Row {
      notes = notes == null ? List.of() : List.copyOf(notes);
    }

    Row withSize(int size) {
      return new Row(name, size, notes);
    }

    Row withNotes(List<String> notes) {
      return new Row(name, size, notes);
    }
  }

  static List<String> withMore(List<String> known, String... more) {
    List<String> found = new ArrayList<>();
    for (String m : more) {
      if (!known.contains(m)) {
        found.add(m);
      }
    }
    if (found.isEmpty()) {
      return known;
    }
    List<String> all = new ArrayList<>(known);
    all.addAll(found);
    return all;
  }

  static Row sized(Row row, List<String> notes) {
    if (row.size() < 0) {
      notes.add("size");
      return row.withSize(0);
    }
    return row.size() > 90 ? shrunk(row, notes) : row;
  }

  static Row shrunk(Row row, List<String> notes) {
    if (row.size() % 2 == 1) {
      notes.add("odd");
    }
    return row.withSize(row.size() / 10);
  }

  static Row read(String name, int size) {
    List<String> notes = new ArrayList<>();
    if (name.length() > 4) {
      notes.add("name");
    }
    Row row = new Row(name, size, notes);
    row = sized(row, notes);
    if (row.size() > 9) {
      notes.add("large");
    }
    System.out.println(row.notes() + " and " + notes);
    return row.withNotes(withMore(notes, "name", name.startsWith("s") ? "s" : "name"));
  }

  static class Shelf {
    Row current;

    boolean put(Row next) {
      if (current != null && !Objects.equals(current.notes(), next.notes())) {
        System.out.println("refused " + next.name());
        return false;
      }
      current = next;
      return true;
    }
  }

  public static void main(String[] args) {
    Shelf shelf = new Shelf();
    String[] names = {"pine", "oak", "spruce", "birch", "sequoia", "yew"};
    int[] sizes = {4, 3, -2, 12, -1, 135};
    for (int i = 0; i < names.length; i++) {
      Row row = read(names[i], sizes[i]);
      System.out.println(row + " " + shelf.put(row));
    }
    System.out.println(new Row("none", 1, null).equals(new Row("none", 1, List.of())));
  }
}
