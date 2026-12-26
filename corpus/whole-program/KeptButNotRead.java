import java.util.*;

/** A side keeps the last card that it played, and nothing ever asks for it. */
public class KeptButNotRead {
    record Card(String name, int cost) {}

    static class Side {
        private final List<Card> deck;
        private Card last;
        private int spent;

        Side(List<Card> deck) {
            this.deck = new ArrayList<>(deck);
        }

        void add(Card card) {
            deck.add(card);
        }

        void play(int index) {
            spent += deck.get(index).cost();
            last = deck.get(index);
        }
    }

    public static void main(String[] args) {
        Card shared = new Card("Knight", 3);
        List<Card> cards = new ArrayList<>(List.of(shared, new Card("Archers", 2)));
        Side a = new Side(cards);
        Side b = new Side(cards);
        a.add(shared);
        b.add(new Card("Giant" + args.length, 5));
        a.play(0);
        a.play(2);
        b.play(1);
        b.play(2);
        System.out.println(a.spent + " " + b.spent + " " + a.deck.size() + " " + (a.deck.get(0) == b.deck.get(0)));
        for (Card c : b.deck) System.out.println(c.name());
    }
}
