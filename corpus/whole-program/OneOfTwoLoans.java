import java.util.*;
/** Methods whose result is a part of one of several things that they are given. */
public class OneOfTwoLoans {
    record Card(String name, int cost, List<Integer> levels) {}
    static String longer(String a, String b) { return a.length() >= b.length() ? a : b; }
    static Card cheaper(Card a, Card b) { if (a.cost() <= b.cost()) return a; return b; }
    static List<Integer> levels(Map<String, Card> cards, Card other, String name) {
        Card c = cards.get(name);
        return c == null ? other.levels() : c.levels();
    }
    static String named(Card c, String fallback) { return c.name().isEmpty() ? fallback : c.name(); }
    public static void main(String[] args) {
        Random r = new Random(3);
        Map<String, Card> cards = new HashMap<>();
        List<Card> all = new ArrayList<>();
        for (int i = 0; i < 5; i++) {
            StringBuilder b = new StringBuilder();
            for (int j = 0; j < i; j++) b.append((char) ('a' + r.nextInt(26)));
            List<Integer> l = new ArrayList<>();
            for (int j = 0; j < i; j++) l.add(j * i);
            Card c = new Card(b.toString(), r.nextInt(10), l);
            cards.put(c.name(), c);
            all.add(c);
        }
        String best = "";
        Card low = all.get(0);
        for (Card c : all) {
            best = longer(best, c.name());
            low = cheaper(low, c);
            System.out.println(named(c, "none") + " " + levels(cards, low, c.name().substring(0, c.name().length() / 2)));
        }
        System.out.println(best.length() + " " + low.cost());
    }
}
