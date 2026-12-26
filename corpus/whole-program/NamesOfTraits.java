import java.util.ArrayList;
import java.util.List;

/** Classes that are called like what every Rust program knows. */
public class NamesOfTraits {
    static class Clone {
        final String of;
        final List<String> marks = new ArrayList<>();

        Clone(String of) {
            this.of = of;
        }
    }

    record From(String place, int day) {}

    interface Card {
        int cost();
    }

    static class Drop implements Card {
        final List<Clone> clones = new ArrayList<>();
        int height = 3;

        public int cost() {
            return height + clones.size();
        }
    }

    static class Extend implements Card {
        final From from;

        Extend(From from) {
            this.from = from;
        }

        public int cost() {
            return from.day() * 2;
        }
    }

    static Card[] deck(From from) {
        Drop drop = new Drop();
        for (String name : List.of("knight", "archer")) {
            Clone clone = new Clone(name);
            clone.marks.add(from.place());
            drop.clones.add(clone);
        }
        drop.height++;
        return new Card[] {drop, new Extend(from), new Extend(new From(from.place() + "!", 1))};
    }

    public static void main(String[] args) {
        From from = new From("arena", 4);
        int total = 0;
        for (Card card : deck(from)) {
            total += card.cost();
            if (card instanceof Drop drop) {
                List<Clone> copy = new ArrayList<>(drop.clones);
                copy.remove(0);
                System.out.println(copy.size() + " of " + drop.clones.size() + " " + copy.get(0).of
                        + copy.get(0).marks);
            }
            if (card instanceof Extend extend && extend.from.equals(from)) {
                System.out.println("same " + extend.from.place());
            }
        }
        System.out.println(total);
    }
}
