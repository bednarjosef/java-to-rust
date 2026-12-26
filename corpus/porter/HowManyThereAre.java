import java.util.*;

public class HowManyThereAre {
    enum Suit { CLUBS, HEARTS, SPADES }

    record Card(Suit suit, int value) {}

    static int ofSuit(List<Card> cards, Suit suit) {
        int n = 0;
        for (Card c : cards) {
            if (c.suit() == suit) {
                n++;
            }
        }
        return n;
    }

    static int longest(List<String> words) {
        int most = 0;
        for (String w : words) {
            if (w.length() > most) {
                most = w.length();
            }
        }
        return most;
    }

    static String picked(List<Card> cards, Random random) {
        if (cards.isEmpty()) {
            return "none";
        }
        Card c = cards.get(random.nextInt(cards.size()));
        return c.suit() + " " + c.value();
    }

    static void shuffled(int[] a, Random random) {
        for (int i = a.length - 1; i > 0; i--) {
            int j = random.nextInt(i + 1);
            int t = a[i];
            a[i] = a[j];
            a[j] = t;
        }
    }

    static int[] perSuit(List<Card> cards) {
        int[] all = new int[Suit.values().length];
        for (Card c : cards) {
            all[c.suit().ordinal()]++;
        }
        return all;
    }

    static class Queue {
        private final int[] items;
        private int first;
        private int count;

        Queue(int room) {
            items = new int[room];
        }

        boolean add(int n) {
            if (count == items.length) {
                return false;
            }
            items[(first + count) % items.length] = n;
            count++;
            return true;
        }

        int take() {
            if (count == 0) {
                return -1;
            }
            int out = items[first];
            first = (first + 1) % items.length;
            count--;
            return out;
        }

        int sum() {
            int sum = 0;
            for (int i = 0; i < count; i++) {
                sum += items[(first + i) % items.length];
            }
            return sum;
        }
    }

    public static void main(String[] args) {
        Random random = new Random(17);
        List<Card> cards = new ArrayList<>();
        System.out.println(ofSuit(cards, Suit.CLUBS) + " " + picked(cards, random) + " " + Arrays.toString(perSuit(cards)));
        for (int i = 0; i < 9; i++) {
            cards.add(new Card(Suit.values()[random.nextInt(3)], random.nextInt(13) + 1));
        }
        for (Suit s : Suit.values()) {
            int n = ofSuit(cards, s);
            System.out.println(s + " " + n + " " + "*".repeat(n) + " " + (n - 4) + " " + 100 * n / cards.size() + "%"
                + " " + Collections.frequency(cards, new Card(s, 5)));
        }
        System.out.println(Arrays.toString(perSuit(cards)) + " " + picked(cards, random));
        long low = cards.stream().filter(c -> c.value() < 7).count();
        System.out.println(low + " " + (low - cards.size()) + " " + (double) low / cards.size());
        System.out.println(longest(List.of()) + " " + longest(List.of("", "abc", "ab")));
        for (int n : new int[] {0, 1, 2, 6}) {
            int[] a = new int[n];
            for (int i = 0; i < n; i++) {
                a[i] = i * i;
            }
            shuffled(a, random);
            System.out.println(Arrays.toString(a));
        }
        for (int room : new int[] {0, 1, 3}) {
            Queue q = new Queue(room);
            for (int i = 1; i < 9; i++) {
                System.out.print(q.add(i * 10) + (i % 3 == 0 ? " " + q.take() + " " : " "));
            }
            System.out.println(q.sum() + " " + q.take() + " " + q.count);
        }
        for (int n : new int[] {0, 1, -1, 96, Integer.MIN_VALUE}) {
            System.out.println(Integer.bitCount(n) + " " + Integer.numberOfTrailingZeros(n) + " "
                + (31 - Integer.numberOfLeadingZeros(n)));
        }
    }
}
