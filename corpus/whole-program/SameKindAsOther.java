import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

/** Names of two kinds, and marks of one, which are equal only to those of their own kind. */
public class SameKindAsOther {
    abstract static class Name {
        final Table table;
        Name next;
        int uses;

        Name(Table table) {
            this.table = table;
        }

        abstract String text();

        @Override
        public final boolean equals(Object obj) {
            if (obj == this) {
                return true;
            }
            if (obj == null || obj.getClass() != getClass()) {
                return false;
            }
            Name that = (Name) obj;
            return table == that.table && text().equals(that.text());
        }

        @Override
        public final int hashCode() {
            return text().length();
        }
    }

    static class Short extends Name {
        final char letter;

        Short(Table table, char letter) {
            super(table);
            this.letter = letter;
        }

        @Override
        String text() {
            return String.valueOf(letter);
        }
    }

    static class Long extends Name {
        final String text;

        Long(Table table, String text) {
            super(table);
            this.text = text;
        }

        @Override
        String text() {
            return text;
        }
    }

    abstract static class Mark {
        int count;
        Mark other;

        @Override
        public boolean equals(Object obj) {
            return obj != null && obj.getClass() == getClass() && ((Mark) obj).count == count;
        }

        @Override
        public int hashCode() {
            return count;
        }
    }

    static class Dot extends Mark {
        Dot(int count) {
            this.count = count;
        }
    }

    static class Table {
        final List<Name> names = new ArrayList<>();
        final Map<String, Name> last = new HashMap<>();

        Name add(Name name) {
            name.next = names.isEmpty() ? null : names.get(names.size() - 1);
            names.add(name);
            last.put(name.text(), name);
            return name;
        }
    }

    public static void main(String[] args) {
        Table table = new Table();
        Name a = table.add(new Short(table, 'a'));
        Name longA = table.add(new Long(table, "a"));
        Name again = table.add(new Short(table, 'a'));
        Name other = new Short(new Table(), 'a');
        System.out.println(a.equals(longA) + " " + a.equals(again) + " " + a.equals(other) + " " + a.equals(a) + " " + a.equals(a.next));
        for (Name name : table.names) {
            name.uses++;
            Name found = table.last.get(name.text());
            found.uses += 10;
            System.out.println(name.text() + " " + found.equals(name) + " " + name.uses + " " + (name.next != null && name.next.equals(longA)));
        }
        Mark one = new Dot(1);
        Mark two = new Dot(2);
        one.other = two;
        two.other = new Dot(1);
        two.other.count += 1;
        System.out.println(one.equals(two) + " " + two.equals(two.other) + " " + one.equals(one.other.other) + " " + one.equals(two.other.other));
    }
}
