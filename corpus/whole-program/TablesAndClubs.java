import java.util.ArrayList;
import java.util.List;

/**
 * Rows that are always found in one table, and members that several clubs share. The rows are named
 * by their positions, and still are once the members, for whom that was tried as well, are elsewhere.
 */
public class TablesAndClubs {
    static class Row {
        final String name;
        int points;

        Row(String name, int points) {
            this.name = name;
            this.points = points;
        }
    }

    static class Table {
        final List<Row> rows = new ArrayList<>();
        int rounds;

        Row best() {
            Row best = rows.get(0);
            for (Row row : rows) {
                if (row.points > best.points) best = row;
            }
            return best;
        }

        void round() {
            Row best = best();
            for (Row row : rows) {
                if (row != best) row.points += 2;
            }
            rounds++;
            best.points -= rounds;
        }
    }

    static class Visitor {
        final String name;
        int visits;
        Visitor friend;

        Visitor(String name) {
            this.name = name;
        }
    }

    static class Club {
        final List<Visitor> members = new ArrayList<>();
        int doors;

        Visitor first() {
            Visitor first = members.get(0);
            for (Visitor m : members) {
                if (m.visits < first.visits) first = m;
            }
            return first;
        }

        void open() {
            Visitor first = first();
            for (Visitor m : members) m.visits++;
            doors++;
            first.visits += doors;
            if (first.friend != null) first.friend.visits++;
        }
    }

    static void join(Club club, Visitor member) {
        club.members.add(member);
    }

    public static void main(String[] args) {
        Table table = new Table();
        table.rows.add(new Row("red", 4));
        table.rows.add(new Row("blue", 7));
        table.rows.add(new Row("green", 5));
        for (int i = 0; i < 5; i++) table.round();
        for (Row row : table.rows) System.out.println(row.name + " " + row.points);

        Visitor ann = new Visitor("Ann");
        Visitor bob = new Visitor("Bob");
        Visitor cat = new Visitor("Cat");
        ann.friend = cat;
        cat.friend = bob;
        Club chess = new Club();
        Club rowing = new Club();
        join(chess, ann);
        join(chess, bob);
        join(rowing, bob);
        join(rowing, cat);
        for (int i = 0; i < 4; i++) {
            chess.open();
            rowing.open();
        }
        for (Visitor m : List.of(ann, bob, cat)) System.out.println(m.name + " " + m.visits);
        System.out.println(table.best().name + " " + rowing.first().name + " " + chess.doors);
    }
}
