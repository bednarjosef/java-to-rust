import java.util.ArrayList;
import java.util.List;

// An element that a loop picks out of a list stays the one in the list: what is done to it shows there.
public class PickedElements {
    static class Tower {
        final String name;
        int health;

        Tower(String name, int health) {
            this.name = name;
            this.health = health;
        }
    }

    static class Field {
        final List<Tower> towers = new ArrayList<>();

        Tower weakest() {
            Tower found = null;
            for (Tower t : towers) {
                if (t.health > 0 && (found == null || t.health < found.health)) {
                    found = t;
                }
            }
            return found;
        }

        Tower named(String name) {
            for (Tower t : towers) {
                if (t.name.equals(name)) {
                    return t;
                }
            }
            return null;
        }
    }

    public static void main(String[] args) {
        Field field = new Field();
        field.towers.add(new Tower("king", 900));
        field.towers.add(new Tower("left", 400));
        field.towers.add(new Tower("right", 600));
        for (int hit = 0; hit < 6; hit++) {
            Tower target = field.weakest();
            target.health = Math.max(0, target.health - 300);
            System.out.println(target.name + " " + target.health);
        }
        field.named("king").health += 5;
        Tower last = null;
        for (Tower t : field.towers) {
            last = t;
        }
        last.health = 77;
        for (Tower t : field.towers) {
            System.out.println(t.name + ": " + t.health);
        }
        System.out.println(field.named("nobody") == null);
    }
}
