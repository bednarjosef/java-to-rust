import java.util.ArrayList;
import java.util.List;

/** Objects that are looked up in a list, handed back, and changed where they were found. */
public class ObjectsFoundAndChanged {
    static class Tower {
        final String name;
        int health;
        Tower next;

        Tower(String name, int health) {
            this.name = name;
            this.health = health;
        }

        void hit(int damage) {
            health = Math.max(0, health - damage);
        }
    }

    static class Field {
        final List<Tower> towers = new ArrayList<>();
        final Tower[] corners = new Tower[2];

        Tower weakest() {
            Tower weakest = null;
            for (Tower tower : towers) {
                if (tower.health > 0 && (weakest == null || tower.health < weakest.health)) {
                    weakest = tower;
                }
            }
            return weakest;
        }

        Tower named(String name) {
            for (Tower tower : towers) {
                if (tower.name.equals(name)) {
                    return tower;
                }
            }
            return null;
        }

        Tower corner(boolean left) {
            return left ? corners[0] : corners[1];
        }
    }

    static class Row {
        final List<Integer> values = new ArrayList<>();
        int sum;
    }

    static Row longest(List<Row> rows) {
        Row longest = rows.get(0);
        for (int i = 1; i < rows.size(); i++) {
            Row row = rows.get(i);
            if (row.values.size() > longest.values.size()) {
                longest = row;
            }
        }
        return longest;
    }

    static Tower strongest(List<Tower> towers) {
        Tower best = towers.get(0);
        for (Tower tower : towers) {
            best = tower.health >= best.health ? tower : best;
        }
        return best;
    }

    public static void main(String[] args) {
        Field field = new Field();
        field.towers.add(new Tower("king", 4000));
        field.towers.add(new Tower("left", 1500));
        field.towers.add(new Tower("right", 1600));
        for (int round = 0; round < 5; round++) {
            Tower target = field.weakest();
            target.hit(500);
            System.out.println(target.name + " " + target.health);
        }
        Tower king = field.named("king");
        if (king != null) {
            king.hit(1);
            king.health -= 9;
        }
        System.out.println("no tower: " + (field.named("queen") == null));
        strongest(field.towers).hit(90);
        for (Tower tower : field.towers) {
            System.out.println(tower.name + " " + tower.health);
        }

        field.corners[0] = new Tower("north", 10);
        field.corners[1] = new Tower("south", 20);
        field.corner(true).hit(3);
        field.corner(false).hit(4);
        System.out.println(field.corners[0].health + " " + field.corners[1].health);

        List<Row> rows = new ArrayList<>();
        for (int i = 0; i < 4; i++) {
            Row row = new Row();
            for (int j = 0; j < i % 3; j++) {
                row.values.add(i + j);
            }
            rows.add(row);
        }
        for (int i = 0; i < 3; i++) {
            Row row = longest(rows);
            row.values.remove(0);
            row.sum++;
        }
        for (Row row : rows) {
            System.out.println(row.values + " " + row.sum);
        }
    }
}
