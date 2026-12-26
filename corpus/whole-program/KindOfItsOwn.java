import java.util.*;
/** The method that makes an object changes what only its kind has. */
public class KindOfItsOwn {
    interface Card { int cost(); }
    static class Fall implements Card {
        final List<String> names = new ArrayList<>();
        int height = 3;
        public int cost() { return height + names.size(); }
    }
    static class More implements Card {
        final int day;
        More(int day) { this.day = day; }
        public int cost() { return day * 2; }
    }
    static Card[] deck(int from) {
        Fall fall = new Fall();
        for (String name : List.of("knight", "archer")) { fall.names.add(name + from); }
        fall.height++;
        return new Card[] {fall, new More(from), new More(1)};
    }
    public static void main(String[] args) {
        int total = 0;
        for (Card card : deck(4)) {
            total += card.cost();
            if (card instanceof Fall fall) { System.out.println(fall.names); }
        }
        System.out.println(total);
    }
}
