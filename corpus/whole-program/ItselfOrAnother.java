import java.util.*;

/** A method that gives another object like its own, or its own, where several places hold it. */
public class ItselfOrAnother {
    record Card(String name, int cost, List<Card> forms) {
        Card form(int i) {
            return i < forms.size() ? forms.get(i) : this;
        }
    }

    record Item(int index, Card spell, int field) {}

    static class Side {
        private final List<Card> deck;
        private final int[] counts;
        private Card last;
        private int lastField;
        private int elixir = 10;

        Side(List<Card> deck) {
            this.deck = List.copyOf(deck);
            this.counts = new int[deck.size()];
        }

        Item item(int index) {
            Card card = deck.get(index);
            return new Item(index, counts[index] > 1 ? card.form(0) : card, counts[index]);
        }

        void play(int index) {
            play(item(index));
        }

        void play(Item item) {
            int index = item.index();
            elixir -= item.spell().cost();
            count(item);
            last = deck.get(index);
            lastField = item.field();
        }

        private void count(Item item) {
            counts[item.index()]++;
        }

        Card last() {
            return last;
        }

        boolean evolved(int index) {
            Card card = deck.get(index);
            Card form = card.form(0);
            return form != card && counts[index] > 1;
        }
    }

    static class Match {
        final List<Side> sides = new ArrayList<>();

        void play(int side, Item item) {
            sides.get(side).play(item);
        }

        void show() {
            for (Side side : sides) {
                Card last = side.last();
                System.out.println((last == null ? "nothing" : last.name()) + " " + side.lastField + " " + side.elixir);
            }
        }
    }

    public static void main(String[] args) {
        Card big = new Card("Big Knight", 4, List.of());
        List<Card> cards = List.of(new Card("Knight", 3, List.of(big)), new Card("Archers", 2, List.of()));
        Match match = new Match();
        match.sides.add(new Side(cards));
        match.sides.add(new Side(cards));
        match.show();
        for (int i = 0; i < 3; i++) {
            match.play(0, match.sides.get(0).item(0));
        }
        match.sides.get(1).play(1);
        match.show();
        System.out.println(match.sides.get(0).evolved(0) + " " + match.sides.get(1).evolved(1));
    }
}
